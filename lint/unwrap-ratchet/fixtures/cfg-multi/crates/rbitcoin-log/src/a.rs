#[cfg(unix)]
#[cfg(test)]
fn test_only() {
    let _ = Some(1).unwrap();
}

#[cfg(test)]
#[allow(dead_code)]
fn allowed() {
    let _ = Some(2).unwrap();
}

fn prod() {
    let _ = Some(3).unwrap();
}

#[cfg(unix)] #[cfg(test)]
fn same_line_attrs() {
    let _ = Some(4).unwrap();
}

fn prod_same() { let _ = Some(5).unwrap(); } #[cfg(test)] fn hidden() { let _ = Some(6).unwrap(); }

#[cfg(test)] fn hidden_first() { let _ = Some(7).unwrap(); } fn prod_after() { let _ = Some(8).unwrap(); }
