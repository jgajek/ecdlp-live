#include "descent_163.hpp"

#include <array>
#include <cstdint>
#include <cstdio>
#include <random>

int main() {
    using char3::Char3_163Descent;
    using char3::GF3_12;
    using char3::Poly12;
    (void)GF3_12::instance();
    const Poly12 h6({GF3_12::ZERO, GF3_12::ZERO, GF3_12::ZERO,
                     GF3_12::ONE, GF3_12::ZERO, GF3_12::ZERO, GF3_12::ONE});
    auto check = [&](uint32_t q0, uint32_t q1) {
        const auto [fast0, fast1] = Char3_163Descent::h6_mod_quadratic(q0, q1);
        const Poly12 reference = Poly12::mod(h6, Poly12({q0, q1, GF3_12::ONE}));
        const uint32_t ref0 = reference.deg() >= 0 ? reference.c[0] : GF3_12::ZERO;
        const uint32_t ref1 = reference.deg() >= 1 ? reference.c[1] : GF3_12::ZERO;
        CHAR3_REQUIRE(fast0 == ref0 && fast1 == ref1,
                      "closed-form Char3-163 H6 remainder differs from polynomial division");
    };
    constexpr std::array<uint32_t, 5> edge = {
        GF3_12::ZERO, GF3_12::ONE, GF3_12::TWO,
        Char3_163Descent::SIGMA, Char3_163Descent::NEG_SIGMA};
    for (uint32_t q0 : edge) for (uint32_t q1 : edge) check(q0, q1);
    std::mt19937_64 rng(0x163273881ULL);
    for (int i = 0; i < 20000; ++i) {
        check(static_cast<uint32_t>(rng() % GF3_12::Q),
              static_cast<uint32_t>(rng() % GF3_12::Q));
    }
    std::printf("Char3-163 H6 remainder: 20,025 exact reference comparisons passed\n");
}
