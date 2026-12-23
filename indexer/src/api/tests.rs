use super::*;
use crate::schema::{build_model_schema, build_request_schema, build_worker_schema};
use axum::{
    body::{to_bytes, Body},
    http::Request,
    response::Response,
};
use serde_json::Value;
use tantivy::{doc, schema::Schema};
use tower::ServiceExt;

fn index(schema: Schema, docs: impl IntoIterator<Item = TantivyDocument>) -> Index {
    let index = Index::create_from_tempdir(schema).unwrap();
    let mut writer = index.writer_with_num_threads(1, 20_000_000).unwrap();
    for doc in docs {
        writer.add_document(doc).unwrap();
    }
    writer.commit().unwrap();
    index
}

fn router() -> Router {
    let (schema, r) = build_request_schema();
    let requests = [
        ("r0", "Alice", "Open", 5u64),
        ("r1", "Alice", "Open", 1),
        ("r2", "Bob", "Open", 3),
        ("r3", "Alice", "Closed", 2),
    ];
    let request_index = index(
        schema,
        requests.map(|(id, requester, status, bits)| {
            doc!(
                r.id => id, r.requester => requester, r.status => status, r.modalities => bits,
                r.content_hash => "ab".repeat(32), r.storage_uri => "ipfs://sample",
                r.fee_amount => 42u64, r.deadline => 200i64, r.commit_deadline => 150i64,
                r.created_at => 100i64,
            )
        }),
    );
    let (schema, w) = build_worker_schema();
    let worker_index = index(
        schema,
        [
            doc!(w.id => "w1", w.operator => "Alice", w.status => "Active", w.modalities => 1u64, w.reputation => 50u64),
            doc!(w.id => "w2", w.operator => "Bob", w.status => "Active", w.modalities => 7u64, w.reputation => 60u64),
        ],
    );
    let (schema, m) = build_model_schema();
    let model_index = index(
        schema,
        [
            doc!(m.id => "m1", m.developer => "Alice", m.status => "Active", m.modalities => 1u64),
            doc!(m.id => "m2", m.developer => "Bob", m.status => "Active", m.modalities => 7u64),
        ],
    );
    create_router(Arc::new(RwLock::new(AppState {
        request_index,
        worker_index,
        model_index,
        request_fields: r,
        worker_fields: w,
        model_fields: m,
    })))
}

async fn call(app: &Router, uri: &str) -> Response {
    app.clone()
        .oneshot(Request::get(uri).body(Body::empty()).unwrap())
        .await
        .unwrap()
}

async fn list(app: &Router, uri: &str) -> Value {
    let response = call(app, uri).await;
    assert_eq!(response.status(), StatusCode::OK);
    serde_json::from_slice(&to_bytes(response.into_body(), 16384).await.unwrap()).unwrap()
}

#[tokio::test]
async fn request_filters_and_pagination() {
    let app = router();
    let fixture: Value =
        serde_json::from_str(include_str!("../../../tests/fixtures/requests.json")).unwrap();
    assert_eq!(
        list(&app, "/requests?status=Open&requester=Alice&modalities=3").await,
        fixture
    );
    let matches = list(&app, "/requests?status=Open&modalities=3").await;
    assert_eq!(matches.as_array().unwrap().len(), 2);
    for offset in 0..2 {
        let page = list(
            &app,
            &format!("/requests?status=Open&modalities=3&limit=1&offset={offset}"),
        )
        .await;
        assert_eq!(page, serde_json::json!([matches[offset]]));
    }
}

#[tokio::test]
async fn worker_and_model_filters() {
    let app = router();
    for (uri, id) in [
        ("/workers?operator=Alice", "w1"),
        ("/workers?min_reputation=60", "w2"),
        ("/workers?modalities=3", "w2"),
        ("/models?developer=Alice", "m1"),
        ("/models?modalities=3", "m2"),
    ] {
        let rows = list(&app, uri).await;
        assert_eq!(rows.as_array().unwrap().len(), 1, "{uri}");
        assert_eq!(rows[0]["id"], id);
    }
}

#[tokio::test]
async fn pagination_bounds() {
    let app = router();
    for path in ["/requests", "/workers", "/models"] {
        for query in ["offset=10001", "limit=0"] {
            assert_eq!(
                call(&app, &format!("{path}?{query}")).await.status(),
                StatusCode::BAD_REQUEST
            );
        }
    }
}

#[test]
fn router_accepts_dynamic_and_search_routes() {
    let (requests, request_fields) = build_request_schema();
    let (workers, worker_fields) = build_worker_schema();
    let (models, model_fields) = build_model_schema();
    let state = AppState {
        request_index: Index::create_in_ram(requests),
        worker_index: Index::create_in_ram(workers),
        model_index: Index::create_in_ram(models),
        request_fields,
        worker_fields,
        model_fields,
    };
    let _router = create_router(Arc::new(RwLock::new(state)));
}
