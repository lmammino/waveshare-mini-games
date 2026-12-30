fn main() {
    // Homebrew on Apple Silicon installs libSDL2 outside the default linker search path.
    if std::path::Path::new("/opt/homebrew/lib").exists() {
        println!("cargo:rustc-link-search=native=/opt/homebrew/lib");
    }
}
