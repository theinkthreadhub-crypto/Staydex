//! Phone app test server: cargo run --example mobile_demo -- /tmp/m.db   (http://127.0.0.1:8787/m)
use setu_lib::{auth, cloud, db, horeca, lan, options, relay};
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
        // first menu item gets Half / Full and an add-on, so the phone and QR pickers can be tried
        let id: i64 = c.query_row("SELECT id FROM items WHERE kind='menu' ORDER BY id LIMIT 1", [], |r| r.get(0)).unwrap();
        let o = |kind: &str, name: &str, price: i64| options::ItemOption { id: 0, item_id: 0, kind: kind.into(), name: name.into(), price };
        options::save(&mut c, id, vec![o("size", "Half", 10000), o("size", "Full", 18000), o("addon", "Extra cheese", 3000)], vec![], false).unwrap();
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
