use std::{env, fs::OpenOptions, io::Write};

fn main() -> std::io::Result<()> {
    let mut record = OpenOptions::new()
        .create(true)
        .append(true)
        .open(env::var_os("FIXTURE").expect("missing fixture log path"))?;
    let args = env::args().skip(1).collect::<Vec<_>>();
    writeln!(record, "{}", args.join(" "))
}
