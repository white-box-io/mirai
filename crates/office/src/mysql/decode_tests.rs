use super::*;

#[test]
fn valid_utf8_cell_stays_utf8() {
    assert_eq!(decode_cell("रमेश".as_bytes()), "रमेश");
}

#[test]
fn invalid_utf8_cell_is_latin1() {
    assert_eq!(decode_cell(&[b'c', b'a', b'f', 0xE9]), "café");
}

#[test]
fn bytes_grid_decodes_each_cell() {
    let mut output = b"id\tname\n1\t".to_vec();
    output.extend_from_slice("रमेश".as_bytes());
    output.extend_from_slice(b"\n2\tcaf");
    output.push(0xE9);
    output.extend_from_slice(b"\n3\tNULL\n");
    let grid = parse_grid_bytes(&output, std::time::Instant::now());
    assert_eq!(grid.columns, vec!["id", "name"]);
    assert_eq!(grid.rows.len(), 3);
    assert_eq!(grid.rows[0][1], "रमेश");
    assert_eq!(grid.rows[1][1], "café");
    assert_eq!(grid.rows[2][1], "NULL");
}
