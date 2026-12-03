use rbitcoin_primitives::median_time::*;

#[test]
fn unsorted_three() {
    let window = MedianWindow::new(&[3, 1, 2]).unwrap();
    assert_eq!(median_time_past_times(window), 2);
}

#[test]
fn even_count_takes_the_upper_middle() {
    let window = MedianWindow::new(&[1, 2, 3, 4]).unwrap();
    assert_eq!(median_time_past_times(window), 3);
}

#[test]
fn at_least_eleven_is_eleven_timestamps() {
    let ten = [1u32; 10];
    assert!(MedianWindow::at_least_eleven(&ten).is_none());
    let eleven = [1u32; 11];
    let window = MedianWindow::at_least_eleven(&eleven).expect("eleven");
    assert_eq!(median_time_past_times(window), 1);
}

#[test]
fn empty_median_time_is_an_error() {
    match MedianWindow::new(&[]) {
        Err(err) => assert!(err.contains("median"), "{err}"),
        Ok(_) => panic!("empty median window"),
    }
}
