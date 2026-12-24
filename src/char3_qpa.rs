//! Statically linked characteristic-three QPA backend.
//!
//! The C++ implementation is credited in third_party/gevermann/README.md.

unsafe extern "C" {
    fn ecdlp_char3_qpa_probe() -> u32;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cxx20_bridge_initializes_verified_frobenius_representation() {
        // SAFETY: the bridge takes no pointers and catches no Rust state.
        assert_eq!(unsafe { ecdlp_char3_qpa_probe() }, 44_336);
    }
}
