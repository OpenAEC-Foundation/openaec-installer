fn main() {
    std::process::exit(openaec_installer_lib::cli(std::env::args().skip(1)));
}
