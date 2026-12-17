#[cfg(not(windows))]
fn main() { eprintln!("This prototype requires Windows and an NTFS source volume."); }

#[cfg(windows)]
mod app {
    use std::{error::Error, ffi::c_void, fs::{self, File, OpenOptions}, io::{self, Read, Seek, SeekFrom}, os::windows::{fs::OpenOptionsExt, io::AsRawHandle}, path::PathBuf, ptr};
    use farc_core::{CodecRegistry, FarcError, open_archive_from_tail, pipeline::{ExtractOptions, extract_archive_from_stream}};
    const CHUNK: u64 = 8 * 1024 * 1024;
    const SET_SPARSE: u32 = 0x0009_00C4;
    const ZERO_DATA: u32 = 0x0009_80C8;
    #[link(name="kernel32")]
    extern "system" {
        fn DeviceIoControl(h: *mut c_void, code: u32, input: *mut c_void, input_len: u32, output: *mut c_void, output_len: u32, returned: *mut u32, overlapped: *mut c_void) -> i32;
    }
    fn ioctl(f: &File, code: u32, input: *mut c_void, len: u32) -> io::Result<()> {
        let mut n = 0u32;
        let ok = unsafe { DeviceIoControl(f.as_raw_handle(), code, input, len, ptr::null_mut(), 0, &mut n, ptr::null_mut()) };
        if ok == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
    }
    #[repr(C)]
    struct Range { start: i64, end: i64 }
    fn punch(f: &File, start: u64, end: u64) -> io::Result<()> {
        let mut r = Range { start: start as i64, end: end as i64 };
        ioctl(f, ZERO_DATA, (&mut r as *mut Range).cast(), std::mem::size_of::<Range>() as u32)
    }
    struct Stream { file: File, pos: u64, released: u64, destructive: bool, preserve_from: u64 }
    impl Read for Stream {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let n = self.file.read(buf)?;
            self.pos += n as u64;
            // The reader is deliberately non-seekable. Bytes already handed to
            // FARC cannot be requested again through this interface.
            let end = self.pos.min(self.preserve_from) / CHUNK * CHUNK;
            if self.destructive && end > self.released {
                punch(&self.file, self.released, end)?;
                self.released = end;
                eprintln!("Read {:.2} GiB | zeroed {:.2} GiB of source ranges", self.pos as f64 / 1073741824., self.released as f64 / 1073741824.);
            }
            Ok(n)
        }
    }
    pub fn run() -> Result<(), Box<dyn Error>> {
        let args: Vec<_> = std::env::args_os().skip(1).collect();
        if args.len() != 3 { return Err("Usage: arcmelt <archive> <new-output-dir> --inspect|--extract|--destroy-source".into()); }
        let src = fs::canonicalize(PathBuf::from(&args[0]))?;
        let out = PathBuf::from(&args[1]);
        let mode = args[2].to_str().ok_or("Invalid mode")?;
        if !["--inspect", "--extract", "--destroy-source"].contains(&mode) { return Err("Unknown mode".into()); }
        let destructive = mode == "--destroy-source";
        let mut f = OpenOptions::new().read(true).write(destructive).share_mode(0).open(&src)?;
        let size = f.metadata()?.len();
        if size == 0 || size > i64::MAX as u64 { return Err("Invalid archive size".into()); }
        let registry = CodecRegistry::with_builtins();
        let mut start = size.saturating_sub(2 * 1024 * 1024);
        let meta = loop {
            let len = size - start;
            if len > 128 * 1024 * 1024 { return Err("Metadata exceeds 128 MiB limit; source unchanged".into()); }
            f.seek(SeekFrom::Start(start))?;
            let mut tail = vec![0; len as usize];
            f.read_exact(&mut tail)?;
            match open_archive_from_tail(&tail, size, &registry) {
                Ok(m) => break m,
                Err(FarcError::NeedMoreTailBytes { required_offset, .. }) if required_offset < start => start = required_offset,
                Err(e) => return Err(e.into()),
            }
        };
        println!("FreeArc metadata parsed. Archive size: {size} bytes. This does not prove all codecs are supported.");
        if mode == "--inspect" { return Ok(()); }
        if out.exists() { return Err("Output must be a new directory".into()); }
        fs::create_dir(&out)?;
        f.seek(SeekFrom::Start(0))?;
        if destructive {
            eprintln!("WARNING: permanently damaging source as extraction runs; no resume or rollback. Use only disposable authorized archives.");
            ioctl(&f, SET_SPARSE, ptr::null_mut(), 0)?;
        }
        let mut stream = Stream { file: f, pos: 0, released: 0, destructive, preserve_from: start };
        let options = ExtractOptions { output_dir: out, verify_crc: true, ram_limit_mb: Some(4096), ..Default::default() };
        let report = extract_archive_from_stream(&mut stream, &meta, &registry, &options, |_| {})?;
        println!("Extraction returned success: {report:?}");
        if destructive { println!("Source is already damaged; remove the remaining sparse archive manually after validating output."); }
        Ok(())
    }
}
#[cfg(windows)]
fn main() { if let Err(e) = app::run() { eprintln!("Stopped: {e}. If destructive mode ran, the source may be irrecoverable."); std::process::exit(1); } }
