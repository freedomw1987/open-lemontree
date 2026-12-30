use lt_catalog::csv_io::{parse, render_csv, ImportFormat};

#[test]
fn m06_unit_csv_bom_quotes_crlf_embedded_newline_round_trip() {
    let input = "\u{feff}sku,barcode,name,price,currency,unit\r\nQ-1,B-1,\"中文，「引號」\n第二行\",12.3400,HKD,件\r\n";
    let parsed = parse(ImportFormat::Csv, input.as_bytes()).unwrap();
    assert_eq!(parsed.rows.len(), 1);
    assert_eq!(parsed.rows[0].row_number, 2);
    assert_eq!(parsed.rows[0].values["name"], "中文，「引號」\n第二行");
    let rendered = render_csv(&parsed.headers, &parsed.rows).unwrap();
    assert!(!rendered.starts_with(&[0xef, 0xbb, 0xbf]));
    let reparsed = parse(ImportFormat::Csv, &rendered).unwrap();
    assert_eq!(reparsed.rows[0].values, parsed.rows[0].values);
}

#[test]
fn m06_unit_json_flattens_custom_fields_without_float_arithmetic() {
    let input = r#"[{"sku":"J1","barcode":"B1","name":"中文","price":"1.2300","currency":"HKD","unit":"件","custom_fields":{"weight":12.5,"material":"足金","active":true}}]"#;
    let parsed = parse(ImportFormat::Json, input.as_bytes()).unwrap();
    assert_eq!(parsed.rows[0].row_number, 1);
    assert_eq!(parsed.rows[0].values["price"], "1.2300");
    assert_eq!(parsed.rows[0].values["custom_fields.weight"], "12.5");
    assert_eq!(parsed.rows[0].values["custom_fields.material"], "足金");
    assert_eq!(parsed.rows[0].values["custom_fields.active"], "true");
}

#[test]
fn m06_unit_malformed_inputs_are_structured_errors_not_panics() {
    for (format, bytes, code) in [
        (
            ImportFormat::Csv,
            b"sku,sku\nA,B\n".as_slice(),
            "DUPLICATE_COLUMN",
        ),
        (ImportFormat::Csv, &[0xff, 0xfe][..], "INVALID_ENCODING"),
        (ImportFormat::Csv, b"sku\n".as_slice(), "EMPTY_IMPORT"),
        (ImportFormat::Json, b"{}".as_slice(), "INVALID_JSON_SHAPE"),
        (ImportFormat::Json, b"[null]".as_slice(), "INVALID_ROW"),
    ] {
        let error = parse(format, bytes).unwrap_err();
        assert_eq!(error.code, code);
        assert!(!error.message.is_empty());
    }
}
