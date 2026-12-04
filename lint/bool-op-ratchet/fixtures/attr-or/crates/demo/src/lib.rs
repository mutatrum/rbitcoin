fn f() {
    let _ = [#[cfg(unix)] || true];
    let _ = [
        #[cfg(
            unix
        )]
        || true
    ];
}
