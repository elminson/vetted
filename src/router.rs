//! An axum router that records every route in the OpenAPI document as it is added.

use std::sync::Arc;

use axum::{
    Router,
    handler::Handler,
    http::header::CONTENT_TYPE,
    response::Html,
    routing::{MethodFilter, MethodRouter, get, on},
};

use crate::spec::{OperationHandler, SpecBuilder};

/// Routes plus their spec. Serves `/openapi.json` and `/docs` (Swagger UI) when finished.
pub struct ApiRouter<S = ()> {
    routes: Vec<(String, MethodRouter<S>)>,
    spec: SpecBuilder,
    last: Option<usize>,
}

macro_rules! method {
    ($name:ident, $filter:ident, $label:literal) => {
        /// Adds a route for this method, documented from the handler's signature.
        pub fn $name<H, T, I, O>(self, path: &str, handler: H) -> Self
        where
            H: Handler<T, S> + OperationHandler<I, O>,
            T: 'static,
        {
            self.route::<H, T, I, O>(MethodFilter::$filter, $label, path, handler)
        }
    };
}

impl<S: Clone + Send + Sync + 'static> ApiRouter<S> {
    pub fn new(title: &str, version: &str) -> Self {
        Self {
            routes: Vec::new(),
            spec: SpecBuilder::new(title, version),
            last: None,
        }
    }

    method!(get, GET, "get");
    method!(post, POST, "post");
    method!(put, PUT, "put");
    method!(patch, PATCH, "patch");
    method!(delete, DELETE, "delete");

    /// Documents another status the most recently added route can return.
    pub fn response(mut self, status: u16, description: &str) -> Self {
        if let Some(index) = self.last {
            self.spec.add_response(index, status, description);
        }
        self
    }

    /// Builds the axum router with `/openapi.json` and `/docs` mounted.
    pub fn into_router(self) -> Router<S> {
        let spec: Arc<str> = self.spec.to_json().to_string().into();
        let mut router = Router::new();
        for (path, methods) in self.routes {
            router = router.route(&path, methods);
        }
        router
            .route(
                "/openapi.json",
                get(
                    move || async move { ([(CONTENT_TYPE, "application/json")], spec.to_string()) },
                ),
            )
            .route("/docs", get(|| async { Html(SWAGGER_UI) }))
    }

    fn route<H, T, I, O>(
        mut self,
        filter: MethodFilter,
        label: &str,
        path: &str,
        handler: H,
    ) -> Self
    where
        H: Handler<T, S> + OperationHandler<I, O>,
        T: 'static,
    {
        self.last = Some(self.spec.add::<H, I, O>(label, path));
        match self.routes.iter_mut().find(|(p, _)| p == path) {
            Some((_, methods)) => *methods = std::mem::take(methods).on(filter, handler),
            None => self.routes.push((path.to_owned(), on(filter, handler))),
        }
        self
    }
}

const SWAGGER_UI: &str = r##"<!doctype html>
<html>
<head>
<meta charset="utf-8">
<title>API docs</title>
<link rel="stylesheet" href="https://cdn.jsdelivr.net/npm/swagger-ui-dist@5/swagger-ui.css">
</head>
<body>
<div id="swagger-ui"></div>
<script src="https://cdn.jsdelivr.net/npm/swagger-ui-dist@5/swagger-ui-bundle.js"></script>
<script>SwaggerUIBundle({ url: "/openapi.json", dom_id: "#swagger-ui" });</script>
</body>
</html>"##;
