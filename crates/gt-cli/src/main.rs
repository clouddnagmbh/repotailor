// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! `gittailor`: see the crate docs of `gt_cli`.

fn main() {
    let code = gt_cli::run(
        std::env::args_os().skip(1).collect(),
        &mut std::io::stdout().lock(),
        &mut std::io::stderr().lock(),
    );
    std::process::exit(code);
}
