//! `pack <setup.exe> <app.exe> <out.exe>`: builds the final installer.

use kesteral_installer::payload;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [setup, app, out] = args.as_slice() else {
        eprintln!("usage: pack <setup.exe> <app.exe> <out.exe>");
        std::process::exit(2);
    };
    let run = || -> std::io::Result<usize> {
        let setup = std::fs::read(setup)?;
        if payload::split(&setup).is_some() {
            return Err(std::io::Error::other("the setup program already contains an app"));
        }
        let packed = payload::append(&setup, &std::fs::read(app)?)?;
        std::fs::write(out, &packed)?;
        Ok(packed.len())
    };
    match run() {
        Ok(n) => println!("Wrote {out} ({:.1} MB)", n as f64 / 1_048_576.0),
        Err(e) => {
            eprintln!("pack failed: {e}");
            std::process::exit(1);
        }
    }
}
