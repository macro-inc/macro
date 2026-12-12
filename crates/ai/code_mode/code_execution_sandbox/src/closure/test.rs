use super::*;

#[test]
fn ldd_output_gives_libraries_and_both_loaders() {
    let output = "\tlinux-vdso.so.1 (0x0000766120c10000)
\tlibgcc_s.so.1 => /nix/store/w-gcc/lib/libgcc_s.so.1 (0x000076611adfd000)
\tlibc.so.6 => /lib/x86_64-linux-gnu/libc.so.6 (0x00007709b5230000)
\t/nix/store/a-glibc/lib/ld-linux-x86-64.so.2 => /nix/store/b-glibc/lib64/ld-linux-x86-64.so.2 (0x0000766120c12000)
\t/lib64/ld-linux-x86-64.so.2 (0x00007709b5498000)
\tstatically linked
";
    let paths: Vec<String> = parse_ldd(output)
        .expect("parses")
        .into_iter()
        .map(|path| path.display().to_string())
        .collect();
    assert_eq!(
        paths,
        [
            "/nix/store/w-gcc/lib/libgcc_s.so.1",
            "/lib/x86_64-linux-gnu/libc.so.6",
            "/nix/store/a-glibc/lib/ld-linux-x86-64.so.2",
            "/nix/store/b-glibc/lib64/ld-linux-x86-64.so.2",
            "/lib64/ld-linux-x86-64.so.2",
        ]
    );
}

#[test]
fn a_missing_library_is_an_error() {
    assert!(parse_ldd("\tlibfoo.so.1 => not found\n").is_err());
}

#[test]
fn this_test_binary_has_an_interpreter() {
    let exe = std::env::current_exe().expect("exe");
    let loader = interpreter(&exe)
        .expect("an ELF")
        .expect("dynamically linked");
    assert!(loader.is_absolute(), "{}", loader.display());
    assert!(program_headers(b"#!/bin/sh\n").is_none());
}
