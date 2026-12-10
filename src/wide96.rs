//! Specialized 96-bit Crandall backend.
word_backend!(
    96,
    17,
    73,
    0xffffffffffffc9e15e67db59,
    2,
    0x6eaad194bd901851b2f6cfaa,
    b"ECDLP96\x02",
    b"ECDLN96\x01",
    ecdlp_core::curves::CurveId::Ecdlp96
);
