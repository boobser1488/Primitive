use super::*;

#[test]
fn what_is_written_as_json_reads_back_as_the_same_json() {
    let value = object(vec![
        ("name", text("ear \"left\" \\ щ\n")),
        ("numbers", numbers(&[0.0, -4.8, 16.0, 0.125, -0.3])),
        ("empty", Json::List(vec![])),
        ("nothing", Json::Null),
        ("deep", object(vec![("list", Json::List(vec![Json::Bool(true); 60]))])),
    ]);
    assert_eq!(Json::parse(&value.pretty()), Ok(value));
}

#[test]
fn a_broken_file_is_named_by_the_line_it_breaks_on() {
    let error = Json::parse("{\n  \"a\": [1, 2,\n  \"b\": }\n").unwrap_err();
    assert!(error.starts_with("line 3"), "{error}");
    assert_eq!(Json::parse("\"\\ud83d\\ude00\""), Ok(Json::Text("\u{1F600}".into())));
}

#[test]
fn a_computed_number_is_written_the_way_a_person_would_type_it() {
    assert_eq!(number(-0.3 - 4.5), "-4.8");
    assert_eq!(number(16.0), "16");
    assert_eq!(number(-0.0), "0");
    assert_eq!(number(0.125), "0.125");
}
