// This file is part of tacd, the LXA TAC system daemon
// Copyright (C) 2026 Pengutronix e.K.
//
// This program is free software; you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation; either version 2 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License along
// with this library; if not, see <https://www.gnu.org/licenses/>.

use tide::{Middleware, Next, Request, http::Url};

pub struct CsrfMiddleware {}

fn get_exactly_one_header<'a, R>(
    req: &'a Request<R>,
    name: &str,
) -> Result<Option<&'a str>, tide::Error> {
    // No header -> not an error, just None
    let mut values = match req.header(name) {
        Some(h) => h.iter(),
        None => return Ok(None),
    };

    let first_header = values.next();
    let second_header = values.next();

    match (first_header, second_header) {
        (Some(first), None) => Ok(Some(first.as_str())),
        (_, Some(_)) => Err(tide::Error::from_str(
            tide::StatusCode::BadRequest,
            "Request contains multiple headers where only one was expected",
        )),
        // A header without any value cannot happen in practice.
        (None, None) => Ok(None),
    }
}

/// Format the authority (the `host[:port]` part) of an `Origin` header the
/// same way it appears in the `Host` header.
fn origin_authority(origin: &str) -> Result<String, tide::Error> {
    let url = Url::parse(origin).map_err(|_| {
        tide::Error::from_str(
            tide::StatusCode::BadRequest,
            "Origin header is not a valid URL",
        )
    })?;

    let host = url.host_str().ok_or_else(|| {
        tide::Error::from_str(
            tide::StatusCode::BadRequest,
            "Origin header does not contain a host",
        )
    })?;

    match url.port() {
        Some(port) => Ok(format!("{}:{}", host, port)),
        None => Ok(host.to_owned()),
    }
}

fn origin_matches<R>(req: &Request<R>) -> Result<bool, tide::Error> {
    let host = get_exactly_one_header(req, "Host")?;
    let origin = get_exactly_one_header(req, "Origin")?;

    // A browser will always send Host.
    // It will not always send Origin, but it will do so when making a
    // request where it may be relevant.
    // If one of them is not present we can short circuit here and
    // accept the request right away.
    let (host, origin) = match (host, origin) {
        (Some(host), Some(origin)) => (host, origin),
        (None, _) | (_, None) => return Ok(true),
    };

    // Origin contains a URL. Parse it and extract the host[:port] part
    // in a way that matches Host.
    let origin = origin_authority(origin)?;

    // Check that both match
    Ok(origin == host)
}

impl CsrfMiddleware {
    pub fn new() -> Self {
        Self {}
    }
}

#[tide::utils::async_trait]
impl<State: Clone + Send + Sync + 'static> Middleware<State> for CsrfMiddleware {
    async fn handle(&self, req: Request<State>, next: Next<'_, State>) -> tide::Result {
        // We want to protect against an attacker running a malicious website
        // that the user is accessing using a modern and non-malicious browser.
        // The browser will send Host and Origin headers when doing cross-origin requests.
        // We can check if these headers are present. If they are they must match.
        if origin_matches(&req)? {
            // Accept requests that do not come from a browser (i.e. users of the API).
            // Accept requests from browsers that _do_ carry the correct CSRF headers.
            Ok(next.run(req).await)
        } else {
            // Block requests from browsers that do not carry the correct CSRF headers.
            Err(tide::Error::from_str(
                tide::StatusCode::Forbidden,
                "Cross-Origin requests from browsers are not allowed",
            ))
        }
    }
}
