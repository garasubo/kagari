use clap::Parser;

#[derive(clap::Parser, Debug)]
struct Args {

}
fn main() -> Result<(), anyhow::Error> {
    let _opts = Args::parse();
    Ok(())
}
