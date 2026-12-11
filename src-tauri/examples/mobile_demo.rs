//! Phone app test server: cargo run --example mobile_demo -- /tmp/m.db   (http://127.0.0.1:8787/m)
use setu_lib::{auth, cloud, db, horeca, lan, relay};
use std::sync::{Arc, Mutex};

#[tokio::main(flavor = "multi_thread")]
async fn main() {
    let path = std::path::PathBuf::from(std::env::args().nth(1).unwrap_or("/tmp/mobile-demo.db".into()));
    let fresh = !path.exists();
    let mut c = db::open(&path).unwrap();
    if fresh {
        db::save_settings(&mut c, [("shop_name".to_string(), "Shubh Cafe".to_string()), ("edition".to_string(), "restaurant".to_string())].into()).unwrap();
        horeca::seed(&mut c, false).unwrap();
        auth::create_user(&c, "9876543210", "Surya", "owner", "1234").unwrap();
        auth::create_user(&c, "9876500001", "Raju", "waiter", "1111").unwrap();
    }
    // optional: CLOUD_URL, CLOUD_HOTEL, CLOUD_PW (+ CLOUD_NEWPW) link a local cloud and relay phone calls over it
    if let (Ok(url), Ok(hotel), Ok(pw)) = (std::env::var("CLOUD_URL"), std::env::var("CLOUD_HOTEL"), std::env::var("CLOUD_PW")) {
        let npw = std::env::var("CLOUD_NEWPW").unwrap_or_default();
        cloud::link(&c, &url, &hotel, &pw, &npw).or_else(|_| cloud::link(&c, &url, &hotel, &npw, "")).unwrap();
        relay::start_phone(path.clone());
        relay::start(path.clone());
        println!("linked {hotel}");
    }
    lan::serve(Arc::new(Mutex::new(c))).await;
}
