use super::{Aes, Neon, PMull, Sha256, Sha512, CAPS_STATIC};

pub const FORCE_DYNAMIC_DETECTION: u32 = !Neon::mask();

#[inline(never)]
fn read_id_aa64isar0_el1() -> u64 {
    let isar0: u64;
    unsafe {
        core::arch::asm!(
            "mrs x0, id_aa64isar0_el1",
            out("x0") isar0,
            options(nomem, nostack, preserves_flags),
        );
    }
    isar0
}

pub fn detect_features() -> u32 {
    const _ASSERT_NEON_DETECTED: () = assert!((CAPS_STATIC & Neon::mask()) == Neon::mask());

    let isar0 = read_id_aa64isar0_el1();
    let mut features = 0;

    let aes = (isar0 >> 4) & 0xf;
    if aes >= 1 {
        features |= Aes::mask();
    }
    if aes >= 2 {
        features |= PMull::mask();
    }

    let sha2 = (isar0 >> 12) & 0xf;
    if sha2 >= 1 {
        features |= Sha256::mask();
    }
    if sha2 >= 2 {
        features |= Sha512::mask();
    }

    features
}
