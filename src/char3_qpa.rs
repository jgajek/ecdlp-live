//! Statically linked characteristic-three QPA backend.
//!
//! The C++ implementation is credited in third_party/gevermann/README.md.

use std::ffi::{CStr, CString};
use std::path::Path;

use num_bigint::BigUint;

use crate::{char3, Result};

unsafe extern "C" {
    #[cfg(test)]
    fn ecdlp_char3_qpa_probe() -> u32;
    fn ecdlp_char3_qpa_run(
        curve: u32,
        table_path: *const std::ffi::c_char,
        x_hex: *const std::ffi::c_char,
        y_hex: *const std::ffi::c_char,
        threads: std::ffi::c_int,
        preload_only: std::ffi::c_int,
        scalar_out: *mut u8,
        scalar_capacity: usize,
        error: *mut std::ffi::c_char,
        error_capacity: usize,
    ) -> std::ffi::c_int;
    fn ecdlp_char3_qpa_prepare(
        curve: u32,
        table_path: *const std::ffi::c_char,
        threads: std::ffi::c_int,
        error: *mut std::ffi::c_char,
        error_capacity: usize,
    ) -> std::ffi::c_int;
}

fn run(
    params: &'static char3::Parameters,
    target: Option<char3::Point>,
    table: &Path,
    threads: usize,
) -> Result<Option<BigUint>> {
    if !matches!(params.m, 97 | 163) || !(1..=256).contains(&threads) {
        return Err("QPA requires char3-97 or char3-163 and 1–256 CPU threads".into());
    }
    let path = table.to_str().ok_or("QPA table path is not UTF-8")?;
    let path = CString::new(path).map_err(|_| "QPA table path contains a NUL byte")?;
    let x = target
        .map(|point| CString::new(point.x.integer(params).to_str_radix(16)))
        .transpose()?;
    let y = target
        .map(|point| CString::new(point.y.integer(params).to_str_radix(16)))
        .transpose()?;
    let mut scalar_bytes = vec![0u8; params.scalar_bytes];
    let mut error = [0 as std::ffi::c_char; 512];
    // SAFETY: every pointer remains live and unmoved for the duration of the
    // call. The C++ function is noexcept, checks widths, and writes at most
    // the supplied scalar/error capacities. No C++ exception enters Rust.
    let status = unsafe {
        ecdlp_char3_qpa_run(
            params.m as u32,
            path.as_ptr(),
            x.as_ref().map_or(std::ptr::null(), |v| v.as_ptr()),
            y.as_ref().map_or(std::ptr::null(), |v| v.as_ptr()),
            threads as std::ffi::c_int,
            i32::from(target.is_none()),
            if target.is_none() {
                std::ptr::null_mut()
            } else {
                scalar_bytes.as_mut_ptr()
            },
            if target.is_none() {
                0
            } else {
                scalar_bytes.len()
            },
            error.as_mut_ptr(),
            error.len(),
        )
    };
    if status != 0 {
        // SAFETY: the C++ bridge NUL-terminates every error buffer it writes,
        // and the buffer starts zeroed even if the bridge fails early.
        let detail = unsafe { CStr::from_ptr(error.as_ptr()) }.to_string_lossy();
        return Err(format!("characteristic-three QPA failed: {detail}").into());
    }
    let Some(target) = target else {
        return Ok(None);
    };
    let scalar = BigUint::from_bytes_be(&scalar_bytes);
    if scalar >= params.order()
        || char3::scalar_mul(params.generator(), &scalar, params) != Some(target)
    {
        return Err("QPA scalar failed independent Rust original-curve verification".into());
    }
    Ok(Some(scalar))
}

pub fn solve(
    params: &'static char3::Parameters,
    target: char3::Point,
    table: &Path,
    threads: usize,
) -> Result<BigUint> {
    run(params, Some(target), table, threads)?.ok_or("QPA returned no scalar".into())
}

pub fn preload(params: &'static char3::Parameters, table: &Path, threads: usize) -> Result<()> {
    run(params, None, table, threads)?;
    Ok(())
}

pub fn prepare(params: &'static char3::Parameters, table: &Path, threads: usize) -> Result<u64> {
    if !matches!(params.m, 97 | 163) || !(1..=256).contains(&threads) {
        return Err("QPA preparation requires char3-97 or char3-163 and 1–256 threads".into());
    }
    if table.exists() || crate::runtime::sidecar(table, ".glog").exists() {
        return Err(format!(
            "QPA table or generator log already exists: {}",
            table.display()
        )
        .into());
    }
    if let Some(parent) = table.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    // The CLI owns the table lock. A killed preparation may leave this exact
    // staging file behind, but cannot expose an incomplete final table.
    let staging = crate::runtime::sidecar(table, ".building");
    if staging.exists() {
        std::fs::remove_file(&staging)?;
    }
    let path = staging.to_str().ok_or("QPA table path is not UTF-8")?;
    let path = CString::new(path).map_err(|_| "QPA table path contains a NUL byte")?;
    let mut error = [0 as std::ffi::c_char; 512];
    // SAFETY: the path and error buffer remain live, and the C++ bridge
    // catches exceptions and bounds all writes by the supplied capacity.
    let status = unsafe {
        ecdlp_char3_qpa_prepare(
            params.m as u32,
            path.as_ptr(),
            threads as std::ffi::c_int,
            error.as_mut_ptr(),
            error.len(),
        )
    };
    if status != 0 {
        let _ = std::fs::remove_file(&staging);
        // SAFETY: the bridge always NUL-terminates the zero-initialized error buffer.
        let detail = unsafe { CStr::from_ptr(error.as_ptr()) }.to_string_lossy();
        return Err(
            format!("characteristic-three factor-base preparation failed: {detail}").into(),
        );
    }
    let expected = if params.m == 97 { 1_773_492 } else { 3_547_252 };
    let size = std::fs::metadata(&staging)?.len();
    if size != expected {
        let _ = std::fs::remove_file(&staging);
        return Err(format!("QPA factor-base table has unexpected size {size}").into());
    }
    // Windows FlushFileBuffers needs a handle opened for writing.
    std::fs::OpenOptions::new()
        .write(true)
        .open(&staging)?
        .sync_all()?;
    std::fs::rename(&staging, table)?;
    crate::runtime::sync_parent(table)?;
    preload(params, table, threads)?;
    Ok(size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cxx20_bridge_initializes_verified_frobenius_representation() {
        // SAFETY: the bridge takes no pointers and catches no Rust state.
        assert_eq!(unsafe { ecdlp_char3_qpa_probe() }, 44_336);
    }

    #[test]
    fn missing_table_is_rejected_before_descent() {
        let params = char3::parameters("char3-97").unwrap();
        let error = preload(params, Path::new("missing-char3-qpa-table.bin"), 1).unwrap_err();
        assert!(error
            .to_string()
            .contains("invalid characteristic-three factor-base table"));
    }
}
