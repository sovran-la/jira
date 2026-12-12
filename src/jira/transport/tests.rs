use super::*;
use serde_json::json;

#[test]
fn test_constructors_set_method_and_body() {
    let get = Request::get("/rest/api/3/myself");
    assert_eq!((get.method, get.body.is_none()), (Method::Get, true));
    let delete = Request::delete("/rest/api/3/issueLink/9");
    assert_eq!(delete.method, Method::Delete);
    let post = Request::post("/rest/api/3/issue", json!({"a": 1}));
    assert_eq!(
        (post.method, post.body),
        (Method::Post, Some(json!({"a": 1})))
    );
    let put = Request::put("/rest/api/3/issue/ENG-1", json!({}));
    assert_eq!(put.method, Method::Put);
}

#[test]
fn test_query_pairs_keep_order_and_repeats() {
    let request = Request::get("/rest/api/3/search/jql")
        .query("jql", "project = ENG")
        .query("fields", "summary")
        .query("fields", "status");
    assert_eq!(request.query.len(), 3);
    assert_eq!(request.query_value("fields"), Some("summary"));
    assert_eq!(request.query_value("jql"), Some("project = ENG"));
    assert_eq!(request.query_value("nope"), None);
}

#[test]
#[should_panic(expected = "must start with /rest/api/3/")]
fn test_a_path_outside_the_api_panics() {
    let _ = Request::get("/rest/agile/1.0/board");
}

#[test]
#[should_panic(expected = "carry no query")]
fn test_a_path_with_a_query_panics() {
    let _ = Request::get("/rest/api/3/project/search?query=ENG");
}

#[test]
#[should_panic(expected = "carry no query")]
fn test_a_path_with_a_fragment_panics() {
    let _ = Request::get("/rest/api/3/myself#x");
}

#[test]
fn test_method_names() {
    let names: Vec<String> = [Method::Get, Method::Post, Method::Put, Method::Delete]
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(names, ["GET", "POST", "PUT", "DELETE"]);
}

#[test]
fn test_response_helpers() {
    let response = Response::json(201, &json!({"id": "1"})).header("Retry-After", "3");
    assert_eq!(
        response.header_value("content-type"),
        Some("application/json")
    );
    assert_eq!(response.header_value("RETRY-AFTER"), Some("3"));
    assert_eq!(response.header_value("x-missing"), None);
    assert_eq!(response.text(), r#"{"id":"1"}"#);
    assert!(response.is_success());
    assert!(Response::new(200, "").is_success());
    assert!(Response::new(299, "").is_success());
    assert!(!Response::new(199, "").is_success());
    assert!(!Response::new(300, "").is_success());
    assert!(!Response::new(404, "").is_success());
    assert_eq!(Response::new(200, vec![0xff, b'a']).text(), "\u{fffd}a");
}

#[test]
fn test_transport_error_messages() {
    assert_eq!(
        TransportError::Connect("refused".into()).to_string(),
        "could not connect: refused"
    );
    assert_eq!(
        TransportError::Timeout("10s".into()).to_string(),
        "timed out: 10s"
    );
    assert_eq!(
        TransportError::Tls("bad cert".into()).to_string(),
        "TLS failed: bad cert"
    );
    assert_eq!(TransportError::Other("odd".into()).to_string(), "odd");
}
