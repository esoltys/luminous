//! The one place in this crate that starts an HTTP client, so that none goes out
//! without a `User-Agent` (#3105). `reqwest` sends none by default, and some
//! servers refuse such requests. The `remote-client-builder` lint keeps the
//! other modules from building their own.

/// Starts an async client that identifies itself as `user_agent`.
pub(crate) fn client_builder(user_agent: &str) -> reqwest::ClientBuilder {
    reqwest::Client::builder().user_agent(user_agent)
}

/// Starts a blocking client that identifies itself as `user_agent`.
pub(crate) fn blocking_client_builder(user_agent: &str) -> reqwest::blocking::ClientBuilder {
    reqwest::blocking::Client::builder().user_agent(user_agent)
}
