fn main() {
    sprites::pack_pictures();
    // Rounded, with noise 40 dB below the voice: exactly, they don't fit in the flash.
    sprites::pack_sounds(Some(10_000));
}
