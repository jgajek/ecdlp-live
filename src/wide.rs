//! Specialized 80-bit Crandall backend (checkpoint compatible with v0.1.0).
word_backend!(
    80,
    65,
    5,
    0xfffffffffe820ef79bab,
    7,
    0x1112b53010172edf2664,
    b"ECDLP80\x02",
    b"ECDLN80\x01",
    ecdlp_core::curves::CurveId::Ecdlp80
);
