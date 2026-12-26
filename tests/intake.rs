use actix_web::{rt::spawn, web};
use pretiola::{forms::SiteConfig, inquiries::Store, startup::run_with_store};
use std::collections::HashMap;
use std::net::TcpListener;
async fn app() -> (String, reqwest::Client, web::Data<Store>) {
    app_with_origin(None).await
}
async fn app_with_origin(origin: Option<&str>) -> (String, reqwest::Client, web::Data<Store>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    let store = web::Data::new(Store::memory());
    let server = run_with_store(
        listener,
        store.clone(),
        SiteConfig {
            origin: origin.unwrap_or(&address).to_owned(),
            production: origin.is_some(),
            trust_fly_proxy: false,
        },
    )
    .unwrap();
    spawn(server);
    (
        address,
        reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap(),
        store,
    )
}
async fn form(
    client: &reqwest::Client,
    address: &str,
    page: &str,
) -> (String, HashMap<String, String>) {
    let response = client
        .get(format!("{address}/{page}.html"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let cookie = response.headers()["set-cookie"]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();
    let html = response.text().await.unwrap();
    let token = html
        .split("name=\"token\" value=\"")
        .nth(1)
        .expect("native form token")
        .split('"')
        .next()
        .unwrap();
    let mut form = HashMap::new();
    for (key, value) in [
        ("token", token),
        ("name", "Test Person"),
        ("email", "synthetic@example.org"),
        ("message", "A synthetic test inquiry."),
        ("consent", "yes"),
    ] {
        form.insert(key.into(), value.into());
    }
    if page == "contribute" {
        form.insert("mode".into(), "professional".into());
    } else {
        form.insert("organization".into(), "Example Ministry".into());
        form.insert("country".into(), "Canada".into());
    }
    (cookie, form)
}
#[actix_web::test]
async fn native_forms_save_redirect_and_deduplicate() {
    let (address, client, _) = app().await;
    for (page, kind) in [
        ("contribute", "contributor"),
        ("for_ministries", "ministry"),
    ] {
        let (cookie, f) = form(&client, &address, page).await;
        let send = || {
            client
                .post(format!("{address}/inquiries/{kind}"))
                .header("Cookie", &cookie)
                .form(&f)
                .send()
        };
        let response = send().await.unwrap();
        assert_eq!(response.status(), 303);
        let location = response.headers()["location"].to_str().unwrap().to_owned();
        let again = send().await.unwrap();
        assert_eq!(again.status(), 303);
        assert_eq!(again.headers()["location"], location);
        let receipt = client.get(&location).send().await.unwrap();
        assert_eq!(receipt.status(), 200);
        let html = receipt.text().await.unwrap();
        assert!(html.contains("We’ve received your message"));
        assert!(html.contains("Keep this reference"));
        assert!(!html.contains("synthetic@example.org"));
    }
    assert_eq!(
        client
            .get(format!("{address}/inquiries/received"))
            .send()
            .await
            .unwrap()
            .status(),
        404
    );
}

#[actix_web::test]
async fn both_public_hosts_accept_native_forms_and_return_canonical_receipts() {
    let apex = "https://pretiola.org";
    let (address, client, _) = app_with_origin(Some(apex)).await;
    for host in ["www.pretiola.org", "pretiola.org"] {
        for (page, kind) in [
            ("contribute", "contributor"),
            ("for_ministries", "ministry"),
        ] {
            let (cookie, mut fields) = form(&client, &address, page).await;
            fields.insert("email".into(), format!("{host}@example.org"));
            let response = client
                .post(format!("{address}/inquiries/{kind}"))
                .header("Host", host)
                .header("Origin", format!("https://{host}"))
                .header("Sec-Fetch-Site", "same-origin")
                .header("Cookie", cookie)
                .form(&fields)
                .send()
                .await
                .unwrap();
            assert_eq!(response.status(), 303, "{host} {page}");
            let location = response.headers()["location"].to_str().unwrap();
            let path = location.strip_prefix(apex).unwrap();
            assert!(path.starts_with("/inquiries/received?receipt="));
            let receipt = client.get(format!("{address}{path}")).send().await.unwrap();
            assert_eq!(receipt.status(), 200);
        }
    }
}

#[actix_web::test]
async fn www_exception_is_limited_to_the_exact_https_origin() {
    let (address, client, _) = app_with_origin(Some("https://pretiola.org")).await;
    let (cookie, fields) = form(&client, &address, "contribute").await;
    for (origin, site) in [
        ("http://www.pretiola.org", "same-origin"),
        ("https://www.pretiola.org:8443", "same-origin"),
        ("https://www.pretiola.org.example.org", "same-origin"),
        ("https://other.pretiola.org", "same-site"),
        ("null", "same-origin"),
        ("https://www.pretiola.org", "cross-site"),
    ] {
        let response = client
            .post(format!("{address}/inquiries/contributor"))
            .header("Cookie", &cookie)
            .header("Origin", origin)
            .header("Sec-Fetch-Site", site)
            .form(&fields)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 403, "{origin} {site}");
    }
}

#[actix_web::test]
async fn forms_separate_volunteers_ministries_and_gifts() {
    let (address, client, _) = app().await;
    for page in ["contribute", "for_ministries"] {
        let html = client
            .get(format!("{address}/{page}.html"))
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        let (intro, rest) = html.split_once("<form method=\"post\"").unwrap();
        let fields = rest.split_once("</form>").unwrap().0;
        assert!(intro.contains("id=\"introduction\""));
        assert!(fields.contains("All fields are required."));
        for retired in ["availability", "timezone", "interests", "referral"] {
            assert!(!fields.contains(&format!("name=\"{retired}\"")));
        }
        assert!(fields.contains("href=\"/privacy.html\""));
        if page == "contribute" {
            assert!(intro.contains("Support the Piglet Project through the Sr. Dolores Foundation"));
            assert!(intro.contains("Request help for your ministry"));
            assert!(fields.contains("Send my introduction"));
            assert_eq!(fields.matches("<option ").count(), 4);
            for choice in ["Share a skill", "Mentor a volunteer", "Learn with a mentor"] {
                assert!(fields.contains(choice));
            }
            assert!(!fields.contains("value=\"donor\""));
            assert!(!fields.contains("value=\"ministry\""));
            assert!(!fields.contains("represent a ministry"));
        } else {
            assert!(fields.contains("Send my request"));
            assert!(fields.contains("who will attend, what questions they have and when"));
            assert!(fields.contains("Country where your ministry works"));
            assert!(!fields.contains("name=\"mode\""));
            assert!(!fields.contains("placement"));
        }
    }
}

#[actix_web::test]
async fn volunteer_roles_and_multiline_messages_work_without_extra_details() {
    let (address, client, _) = app().await;
    for role in ["professional", "mentoring", "learning", "unrecognized"] {
        let (cookie, mut f) = form(&client, &address, "contribute").await;
        f.insert("mode".into(), role.into());
        f.insert(
            "message".into(),
            "A test introduction.\r\nTwo hours each month.".into(),
        );
        let response = client
            .post(format!("{address}/inquiries/contributor"))
            .header("Cookie", cookie)
            .form(&f)
            .send()
            .await
            .unwrap();
        if role == "unrecognized" {
            assert_eq!(response.status(), 422);
            let html = response.text().await.unwrap();
            assert!(html.contains("Choose how you’d like to volunteer."));
            assert!(html.contains("href=\"#mode\""));
        } else {
            assert_eq!(response.status(), 303);
        }
    }
}

#[actix_web::test]
async fn parish_requests_preserve_the_message_when_details_are_missing() {
    let (address, client, _) = app().await;
    let (cookie, mut f) = form(&client, &address, "for_ministries").await;
    f.remove("country");
    f.remove("consent");
    f.insert(
        "message".into(),
        "A talk for parish leaders.\r\nNext May.".into(),
    );
    let response = client
        .post(format!("{address}/inquiries/ministry"))
        .header("Cookie", cookie)
        .form(&f)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 422);
    let html = response.text().await.unwrap();
    assert!(html.contains("Please check your request"));
    assert!(html.contains("Enter the country where your ministry works."));
    assert!(html.contains("Confirm that you can write on behalf of your ministry"));
    assert!(html.contains("A talk for parish leaders.\nNext May."));
    assert!(!html.contains("id=\"error-message\""));
}

#[actix_web::test]
async fn previously_open_forms_keep_their_answers_during_corrections() {
    let (address, client, _) = app().await;
    for old_role in ["donor", "ministry"] {
        let (cookie, mut f) = form(&client, &address, "contribute").await;
        f.insert("mode".into(), old_role.into());
        f.insert("referral".into(), "Parish bulletin".into());
        f.remove("consent");
        let url = format!("{address}/inquiries/contributor");
        let response = client
            .post(&url)
            .header("Cookie", &cookie)
            .form(&f)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 422);
        let html = response.text().await.unwrap();
        assert!(html.contains(&format!("value=\"{old_role}\" selected")));
        assert!(html.contains("value=\"Parish bulletin\""));
        assert!(html.contains("I agree to be contacted about this message."));
        f.insert("consent".into(), "yes".into());
        let response = client
            .post(&url)
            .header("Cookie", &cookie)
            .form(&f)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 303);
    }
}

#[actix_web::test]
async fn errors_preserve_and_escape_input_without_saving() {
    let (address, client, _) = app().await;
    let (cookie, mut f) = form(&client, &address, "contribute").await;
    f.insert("email".into(), "not an email".into());
    f.insert("message".into(), "<script>alert('x')</script>".into());
    let response = client
        .post(format!("{address}/inquiries/contributor"))
        .header("Cookie", cookie)
        .form(&f)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 422);
    let html = response.text().await.unwrap();
    assert!(html.contains("not an email"));
    assert!(html.contains("&lt;script&gt;"));
    assert!(!html.contains("<script>alert"));
    assert!(html.contains("aria-invalid=\"true\""));
}
#[actix_web::test]
async fn cross_site_tokens_and_oversized_requests_are_rejected() {
    let (address, client, _) = app().await;
    let (cookie, f) = form(&client, &address, "contribute").await;
    let url = format!("{address}/inquiries/contributor");
    for origin in ["https://evil.example", "https://www.pretiola.org"] {
        let response = client
            .post(&url)
            .header("Cookie", &cookie)
            .header("Origin", origin)
            .form(&f)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 403);
    }
    assert_eq!(
        client.post(&url).form(&f).send().await.unwrap().status(),
        403
    );
    assert_eq!(
        client
            .post(&url)
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body("message=".to_owned() + &"a".repeat(70000))
            .send()
            .await
            .unwrap()
            .status(),
        400
    );
}
#[actix_web::test]
async fn spoofed_forwarding_headers_do_not_bypass_network_limits() {
    let (address, client, _) = app().await;
    for i in 0..6 {
        let (cookie, mut f) = form(&client, &address, "contribute").await;
        f.insert("email".into(), format!("test{i}@example.org"));
        f.insert("message".into(), format!("Synthetic inquiry {i}"));
        let r = client
            .post(format!("{address}/inquiries/contributor"))
            .header("Cookie", cookie)
            .header("X-Forwarded-For", format!("192.0.2.{i}"))
            .header("Fly-Client-IP", format!("192.0.2.{i}"))
            .form(&f)
            .send()
            .await
            .unwrap();
        assert_eq!(r.status().as_u16(), if i < 5 { 303 } else { 429 });
    }
}
