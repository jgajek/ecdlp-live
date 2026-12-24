// Local static-link bridge for gevermann's MIT-licensed QPA implementation.
// The imported arithmetic and descent sources remain unchanged under
// third_party/gevermann/char3/. Rust retains final original-curve checks.
#include "descent_163.hpp"

#include <cstdint>

extern "C" uint32_t ecdlp_char3_qpa_probe() noexcept {
    char3::Char3_97FrobRep rep;
    return rep.num_orbits;
}
