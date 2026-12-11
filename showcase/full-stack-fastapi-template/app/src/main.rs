//! Full Stack FastAPI Project, generated from `app.main:app` by fastapi2vetted.

mod crud;
mod deps;
mod gateway;
mod handlers;
mod models;
mod params;
mod security;
mod state;
mod utils;

use vetted::ApiRouter;

use crate::state::AppState;

#[tokio::main]
async fn main() {
    let state = AppState::from_env();
    let api = ApiRouter::<AppState>::new("Full Stack FastAPI Project", "0.1.0")
        .routes(vetted::routes![
            handlers::login_access_token,
            handlers::test_token,
            handlers::recover_password,
            handlers::reset_password,
            handlers::recover_password_html_content,
            handlers::read_users,
            handlers::create_user,
            handlers::update_user_me,
            handlers::update_password_me,
            handlers::read_user_me,
            handlers::delete_user_me,
            handlers::register_user,
            handlers::read_user_by_id,
            handlers::update_user,
            handlers::delete_user,
            handlers::test_email,
            handlers::health_check,
            handlers::read_items,
            handlers::read_item,
            handlers::create_item,
            handlers::update_item,
            handlers::delete_item,
            handlers::create_user_2,
        ])
        .into_router()
        .with_state(state);
    let app = gateway::wrap(api);

    let addr = std::env::var("ADDR").unwrap_or_else(|_| "127.0.0.1:8000".into());
    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .expect("bind address");
    println!("listening on http://{addr} (docs at /docs)");
    axum::serve(listener, app).await.expect("serve");
}
