//! mirai-cli.exe: Mirai's terminal commands (a console program, so the terminal waits and shows the output).

fn main() -> anyhow::Result<()> {
    mirai::run_cli_program()
}
