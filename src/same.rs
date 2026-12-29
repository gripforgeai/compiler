// Whether two texts are the same, for rustc while it compiles: written as it is in the lib.rs of a game with code
// (crate_gen.rs `digest_rs`). Read 1 KiB at a turn: rustc counts the turns of a loop it computes, refuses to go past two
// million (`long_running_const_eval`), and takes its time for each; byte by byte, 500 kB were too much.
#[allow(clippy::many_single_char_names)]
const fn same(a: &[u8], b: &[u8]) -> bool {
    const WORDS: usize = 64;
    type Block = [u128; WORDS];
    const BLOCK: usize = WORDS * 16;
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while a.len() - i >= BLOCK {
        // SAFETY: BLOCK bytes are left from `i` in each, read as whole numbers wherever they start.
        let (x, y) = unsafe {
            (
                a.as_ptr().add(i).cast::<Block>().read_unaligned(),
                b.as_ptr().add(i).cast::<Block>().read_unaligned(),
            )
        };
        macro_rules! differ {
            ($($k:literal)*) => { $((x[$k] ^ y[$k]))|* };
        }
        let d = differ!(0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31
            32 33 34 35 36 37 38 39 40 41 42 43 44 45 46 47 48 49 50 51 52 53 54 55 56 57 58 59 60 61 62 63);
        if d != 0 {
            return false;
        }
        i += BLOCK;
    }
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}
