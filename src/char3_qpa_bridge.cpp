// Local static-link bridge for gevermann's MIT-licensed QPA implementation.
// The imported arithmetic and descent sources remain unchanged under
// third_party/gevermann/char3/. Rust retains final original-curve checks.
#include "descent_163.hpp"

#include <cerrno>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <exception>
#include <filesystem>
#include <fstream>
#include <stdexcept>
#include <string>
#include <system_error>
#include <vector>

int ecdlp_char3_qpa_prepare97_main(int argc, char** argv);
int ecdlp_char3_qpa_prepare163_main(int argc, char** argv);

namespace {

void set_error(char* out, size_t capacity, const char* message) noexcept {
    if (out != nullptr && capacity != 0) {
        std::snprintf(out, capacity, "%s", message);
    }
}

bool load_glog(const std::string& path, const std::string& fingerprint,
               const char3::U320& order, char3::U320& out) {
    std::ifstream in(path);
    std::string hex, stored_fingerprint, extra;
    if (!in || !(in >> hex >> stored_fingerprint) || (in >> extra) ||
        stored_fingerprint != fingerprint) {
        return false;
    }
    char3::U320 value(0);
    if (!char3::U320::try_from_hex(hex, value) || value.is_zero() || value >= order) {
        return false;
    }
    out = value;
    return true;
}

bool save_glog(const std::string& path, const std::string& fingerprint,
               const char3::U320& value) {
    const std::string temporary = char3::make_unique_tmp_path(path);
    {
        std::ofstream out(temporary, std::ios::trunc);
        if (!out) return false;
        out << value.to_hex() << ' ' << fingerprint << '\n';
        out.flush();
        out.close();
        if (!out) {
            std::remove(temporary.c_str());
            return false;
        }
    }
    // std::filesystem::rename replaces an existing destination on Windows as
    // well as POSIX, so a malformed stale cache can be repaired atomically.
    std::error_code rename_error;
    std::filesystem::rename(temporary, path, rename_error);
    if (rename_error) {
        std::remove(temporary.c_str());
        return false;
    }
    return true;
}

template<class Cfg, class Rep, class Table, class Descent>
void run_with_rep(const Rep& rep, const char* table_path, const char* x_hex,
                  const char* y_hex, int threads, bool preload_only,
                  unsigned char* scalar_out, size_t scalar_capacity) {
    using Curve = char3::Char3Curve<Cfg>;
    using Field = char3::GF3m<Cfg>;
    Table table;
    if (!table.load(table_path) || table.num_orbits != rep.num_orbits ||
        table.n_mod != rep.n_mod) {
        throw std::runtime_error("invalid characteristic-three factor-base table");
    }
    Descent descent(rep, table);
    const auto generator = Curve::generator();
    const auto order = Curve::n_order();
    const std::string glog_path = std::string(table_path) + ".glog";
    const std::string fingerprint = table.fingerprint_hex();
    char3::U320 log_g(0);
    if (!load_glog(glog_path, fingerprint, order, log_g)) {
        const auto e_gg = char3::tate_pairing(generator, generator);
        const auto mapped_g = rep.map_pairing_element(e_gg);
        log_g = descent.individual_log(mapped_g, threads, false);
        if (log_g.is_zero() || log_g >= order) {
            throw std::runtime_error("generator field logarithm is invalid");
        }
        // A solve can continue without the optional cache. A preload command
        // must report failure if the promised file was not written.
        if (!save_glog(glog_path, fingerprint, log_g) && preload_only) {
            throw std::runtime_error("failed to save generator field-log cache");
        }
    }
    if (preload_only) return;

    char3::U320 x(0), y(0);
    if (!char3::U320::try_from_hex(x_hex, x) ||
        !char3::U320::try_from_hex(y_hex, y) ||
        x >= Curve::q_order() || y >= Curve::q_order()) {
        throw std::runtime_error("invalid characteristic-three target coordinates");
    }
    const auto target = char3::CurvePoint<Cfg>::affine(
        Field::from_int(x), Field::from_int(y));
    if (!Curve::is_on_curve(target) || !Curve::scalar_mul(order, target).inf) {
        throw std::runtime_error("target is outside the expected curve subgroup");
    }
    const auto e_qg = char3::tate_pairing(target, generator);
    const auto mapped_q = rep.map_pairing_element(e_qg);
    const auto log_q = descent.individual_log(mapped_q, threads, false);
    const auto scalar = char3::U320::mul_mod(
        log_q, char3::U320::inv_mod_prime(log_g, order), order);
    if (!(Curve::scalar_mul(scalar, generator) == target)) {
        throw std::runtime_error("QPA scalar failed the original-curve check");
    }
    const auto bytes = scalar.to_bytes_be(scalar_capacity);
    std::memcpy(scalar_out, bytes.data(), bytes.size());
}

} // namespace

extern "C" uint32_t ecdlp_char3_qpa_probe() noexcept {
    char3::Char3_97FrobRep rep;
    return rep.num_orbits;
}

// curve is 97 or 163. Returning a scalar to Rust avoids printing or saving a
// private key in the imported command-line implementation. Rust independently
// checks the scalar against its own point arithmetic before signing a proof.
extern "C" int ecdlp_char3_qpa_run(
    uint32_t curve, const char* table_path, const char* x_hex, const char* y_hex,
    int threads, int preload_only, unsigned char* scalar_out,
    size_t scalar_capacity, char* error, size_t error_capacity) noexcept {
    set_error(error, error_capacity, "");
    if (table_path == nullptr || table_path[0] == '\0' || threads < 1 ||
        threads > 256 || (preload_only != 0 && preload_only != 1) ||
        (!preload_only && (x_hex == nullptr || y_hex == nullptr ||
                           scalar_out == nullptr))) {
        set_error(error, error_capacity, "invalid QPA bridge arguments");
        return 1;
    }
    try {
        if (curve == 97) {
            if (!preload_only && scalar_capacity != char3::Char3_97Cfg::SCALAR_BYTES) {
                throw std::invalid_argument("wrong char3-97 scalar width");
            }
            char3::Char3_97FrobRep rep;
            run_with_rep<char3::Char3_97Cfg, char3::Char3_97FrobRep,
                         char3::FactorBaseTable, char3::Char3_97Descent>(
                rep, table_path, x_hex, y_hex, threads, preload_only,
                scalar_out, scalar_capacity);
        } else if (curve == 163) {
            if (!preload_only && scalar_capacity != char3::Char3_163Cfg::SCALAR_BYTES) {
                throw std::invalid_argument("wrong char3-163 scalar width");
            }
            char3::Char3_163FrobRep rep(/*need_isomorphism=*/true);
            run_with_rep<char3::Char3_163Cfg, char3::Char3_163FrobRep,
                         char3::FactorBaseTable163, char3::Char3_163Descent>(
                rep, table_path, x_hex, y_hex, threads, preload_only,
                scalar_out, scalar_capacity);
        } else {
            throw std::invalid_argument("unsupported QPA curve");
        }
        return 0;
    } catch (const std::exception& ex) {
        set_error(error, error_capacity, ex.what());
    } catch (...) {
        set_error(error, error_capacity, "unknown C++ QPA failure");
    }
    return 2;
}

extern "C" int ecdlp_char3_qpa_prepare(
    uint32_t curve, const char* table_path, int threads,
    char* error, size_t error_capacity) noexcept {
    set_error(error, error_capacity, "");
    if (table_path == nullptr || table_path[0] == '\0' || threads < 1 ||
        threads > 256 || (curve != 97 && curve != 163)) {
        set_error(error, error_capacity, "invalid QPA preparation arguments");
        return 1;
    }
    try {
        std::string thread_count = std::to_string(threads);
        char name[] = "ecdlp-char3-prepare";
        char out_arg[] = "--out";
        char threads_arg[] = "--threads";
        char* argv[] = {name, out_arg, const_cast<char*>(table_path),
                        threads_arg, thread_count.data(), nullptr};
        const int status = curve == 97
            ? ecdlp_char3_qpa_prepare97_main(5, argv)
            : ecdlp_char3_qpa_prepare163_main(5, argv);
        if (status == 0) return 0;
        set_error(error, error_capacity, "factor-base preparation failed; see native stderr");
    } catch (const std::exception& ex) {
        set_error(error, error_capacity, ex.what());
    } catch (...) {
        set_error(error, error_capacity, "unknown C++ factor-base preparation failure");
    }
    return 2;
}
