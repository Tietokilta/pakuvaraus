//! utoipa models `OpenAPI` 3.2, where a response description is optional and an
//! empty one is dropped, but it labels the document 3.1, where every response
//! needs one. openapi-typescript accepts the invalid document, so check here.

#[test]
fn every_response_has_a_description() {
    let spec = serde_json::to_value(pakuvaraus::openapi()).unwrap();
    let paths = spec.get("paths").and_then(|p| p.as_object()).unwrap();
    assert!(!paths.is_empty());
    for (path, item) in paths {
        for (method, operation) in item.as_object().unwrap() {
            let Some(responses) = operation.get("responses").and_then(|r| r.as_object()) else {
                continue;
            };
            for (status, response) in responses {
                let description = response.get("description").and_then(|d| d.as_str());
                assert!(
                    description.is_some_and(|d| !d.is_empty()),
                    "{method} {path} {status} has no description"
                );
            }
        }
    }
}
