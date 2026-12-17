use std::{env, fs::OpenOptions, io::Write};

fn main() -> std::io::Result<()> {
    #[cfg(inno)]
    std::hint::black_box(b"Inno Setup Setup Data (6.7.0)\0rDlPtS");
    #[cfg(nsis)]
    std::hint::black_box(b"\xef\xbe\xad\xdeNullsoftInst");
    let mut record = OpenOptions::new()
        .create(true)
        .append(true)
        .open(env::var_os("FIXTURE").expect("missing fixture log path"))?;
    let args = env::args().skip(1).collect::<Vec<_>>();
    writeln!(record, "{}", args.join(" "))
}
