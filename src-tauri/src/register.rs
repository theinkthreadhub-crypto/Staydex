//! Police guest register and Form C (foreign guests).
//!
//! Indian hotels keep a register of every guest for the local police, and report every foreign guest on
//! Form C (Bureau of Immigration, indianfrro.gov.in) within 24 hours of arrival. The front desk fills the extra
//! details at check-in (or the guest fills them through the online check-in link); this module stores them on the
//! stay and gives the register for any dates, with what is still missing. HoReCa One does not submit Form C:
//! it prints the details ready to type into the portal.

use crate::db::{self, e, Res};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

/// Passport and visa of a foreign guest (Form C).
#[derive(Deserialize, Serialize, Default, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Foreign {
    pub dob: String,
    pub passport_no: String,
    pub passport_place: String,
    pub passport_issued: String,
    pub passport_expiry: String,
    pub visa_no: String,
    pub visa_type: String,
    pub visa_place: String,
    pub visa_issued: String,
    pub visa_expiry: String,
    /// date of arrival in India
    pub arrived_india: String,
    /// country / port the guest arrived from
    pub arrived_from: String,
    pub contact_abroad: String,
}

/// The register details beyond name, mobile, ID and address.
#[derive(Deserialize, Serialize, Default, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct GuestReg {
    pub gender: String,
    pub age: i64,
    pub nationality: String,
    pub coming_from: String,
    pub going_to: String,
    pub purpose: String,
    pub foreign: Foreign,
}

pub fn is_foreign(nationality: &str) -> bool {
    let n = nationality.trim().to_lowercase();
    !n.is_empty() && n != "indian" && n != "india"
}

fn cut(s: &str, n: usize) -> String {
    s.trim().chars().filter(|c| !c.is_control()).take(n).collect()
}

fn day(s: &str) -> String {
    let s = s.trim();
    if chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").is_ok() { s.into() } else { String::new() }
}

/// Trims and limits every field; a guest with no nationality is Indian.
pub fn clean(r: &GuestReg) -> GuestReg {
    let g = r.gender.trim().to_lowercase();
    let gender = match g.chars().next() {
        Some('m') => "Male",
        Some('f') => "Female",
        Some('o') | Some('t') => "Other",
        _ => "",
    };
    let nationality = if r.nationality.trim().is_empty() { "Indian".to_string() } else { cut(&r.nationality, 40) };
    let f = &r.foreign;
    let foreign = if is_foreign(&nationality) {
        Foreign {
            dob: day(&f.dob),
            passport_no: cut(&f.passport_no, 20).to_uppercase(),
            passport_place: cut(&f.passport_place, 40),
            passport_issued: day(&f.passport_issued),
            passport_expiry: day(&f.passport_expiry),
            visa_no: cut(&f.visa_no, 25).to_uppercase(),
            visa_type: cut(&f.visa_type, 30),
            visa_place: cut(&f.visa_place, 40),
            visa_issued: day(&f.visa_issued),
            visa_expiry: day(&f.visa_expiry),
            arrived_india: day(&f.arrived_india),
            arrived_from: cut(&f.arrived_from, 60),
            contact_abroad: cut(&f.contact_abroad, 120),
        }
    } else {
        Foreign::default()
    };
    GuestReg {
        gender: gender.into(),
        age: r.age.clamp(0, 120),
        nationality,
        coming_from: cut(&r.coming_from, 60),
        going_to: cut(&r.going_to, 60),
        purpose: cut(&r.purpose, 40),
        foreign,
    }
}

/// A foreign guest cannot be checked in without a passport number (Form C needs it within 24 hours).
pub fn check(r: &GuestReg) -> Res<()> {
    if is_foreign(&r.nationality) && r.foreign.passport_no.is_empty() {
        return Err("Foreign guest: enter the passport number (needed for Form C)".into());
    }
    Ok(())
}

/// Saves the register details on a stay (inside the check-in transaction or later from the register).
pub fn save(conn: &Connection, stay_id: i64, r: &GuestReg) -> Res<()> {
    let r = clean(r);
    check(&r)?;
    let doc = if is_foreign(&r.nationality) { serde_json::to_string(&r.foreign).map_err(e)? } else { String::new() };
    let n = conn
        .execute(
            "UPDATE hrc_stays SET gender=?1, age=?2, nationality=?3, coming_from=?4, going_to=?5, purpose=?6, foreign_doc=?7, updated_at=?8 WHERE id=?9",
            params![r.gender, r.age, r.nationality, r.coming_from, r.going_to, r.purpose, doc, db::now_iso(), stay_id],
        )
        .map_err(e)?;
    if n == 0 {
        return Err("Stay not found".into());
    }
    Ok(())
}

/// Front desk fixes or completes a guest's details after check-in (name, ID and address too).
#[derive(Deserialize, Debug)]
pub struct GuestEdit {
    pub stay_id: i64,
    pub guest: String,
    pub phone: String,
    pub id_type: String,
    pub id_proof: String,
    pub address: String,
    pub reg: GuestReg,
}

pub fn edit(conn: &mut Connection, g: GuestEdit) -> Res<()> {
    if g.guest.trim().is_empty() {
        return Err("Guest name is required".into());
    }
    let tx = conn.transaction().map_err(e)?;
    let n = tx
        .execute(
            "UPDATE hrc_stays SET guest=?1, phone=?2, id_type=?3, id_proof=?4, address=?5 WHERE id=?6",
            params![cut(&g.guest, 80), db::phone10(&g.phone), cut(&g.id_type, 30), cut(&g.id_proof, 40), cut(&g.address, 200), g.stay_id],
        )
        .map_err(e)?;
    if n == 0 {
        return Err("Stay not found".into());
    }
    save(&tx, g.stay_id, &g.reg)?;
    db::audit(&tx, "guest_details_changed", &format!("stay {}", g.stay_id))?;
    tx.commit().map_err(e)
}

#[derive(Serialize, Debug)]
pub struct RegRow {
    pub stay_id: i64,
    pub room: String,
    pub guest: String,
    pub phone: String,
    pub address: String,
    pub id_type: String,
    pub id_proof: String,
    pub guests: i64,
    pub check_in: String,
    pub check_out: Option<String>,
    pub status: String,
    pub reg: GuestReg,
    pub has_photo: bool,
    /// what the register or Form C still needs
    pub missing: Vec<String>,
}

pub fn missing(row: &RegRow) -> Vec<String> {
    let mut m = vec![];
    let r = &row.reg;
    if row.id_proof.trim().is_empty() && !row.has_photo {
        m.push("ID".into());
    }
    if row.address.trim().is_empty() {
        m.push("Address".into());
    }
    if r.gender.is_empty() {
        m.push("Gender".into());
    }
    if r.age == 0 && r.foreign.dob.is_empty() {
        m.push("Age".into());
    }
    if r.coming_from.is_empty() {
        m.push("Coming from".into());
    }
    if is_foreign(&r.nationality) {
        let f = &r.foreign;
        if f.passport_no.is_empty() {
            m.push("Passport".into());
        }
        if f.visa_no.is_empty() {
            m.push("Visa".into());
        }
        if f.arrived_india.is_empty() {
            m.push("Arrival in India".into());
        }
    }
    m
}

/// Every guest who checked in between two dates (YYYY-MM-DD), oldest first.
pub fn register(conn: &Connection, from: &str, to: &str) -> Res<Vec<RegRow>> {
    for d in [from, to] {
        if chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").is_err() {
            return Err("Choose a valid date range".into());
        }
    }
    let mut st = conn
        .prepare(
            "SELECT s.id, m.no, s.guest, s.phone, s.address, s.id_type, s.id_proof, s.guests, s.check_in, s.check_out, s.status,
                    s.gender, s.age, s.nationality, s.coming_from, s.going_to, s.purpose, s.foreign_doc,
                    EXISTS(SELECT 1 FROM guest_ids g WHERE g.stay_id = s.id)
             FROM hrc_stays s JOIN hrc_rooms m ON m.id = s.room_id
             WHERE s.check_in >= ?1 AND s.check_in < date(?2, '+1 day')
             ORDER BY s.check_in, s.id",
        )
        .map_err(e)?;
    let rows = st
        .query_map(params![from, to], |r| {
            let doc: String = r.get(17)?;
            Ok(RegRow {
                stay_id: r.get(0)?,
                room: r.get(1)?,
                guest: r.get(2)?,
                phone: r.get(3)?,
                address: r.get(4)?,
                id_type: r.get(5)?,
                id_proof: r.get(6)?,
                guests: r.get(7)?,
                check_in: r.get(8)?,
                check_out: r.get(9)?,
                status: r.get(10)?,
                reg: GuestReg {
                    gender: r.get(11)?,
                    age: r.get(12)?,
                    nationality: { let n: String = r.get(13)?; if n.is_empty() { "Indian".into() } else { n } },
                    coming_from: r.get(14)?,
                    going_to: r.get(15)?,
                    purpose: r.get(16)?,
                    foreign: serde_json::from_str(&doc).unwrap_or_default(),
                },
                has_photo: r.get(18)?,
                missing: vec![],
            })
        })
        .map_err(e)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(e)?;
    Ok(rows.into_iter().map(|mut r| { r.missing = missing(&r); r }).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn room_and_stay(c: &mut Connection) -> i64 {
        c.execute("INSERT INTO hrc_rooms(uid,no,type,rate,gst,updated_at) VALUES ('r1','101','Deluxe',150000,12,'2026-01-01')", []).unwrap();
        let room: i64 = c.last_insert_rowid();
        crate::horeca::check_in(c, serde_json::from_value(serde_json::json!({
            "room_id": room, "guest": "Ravi Kumar", "phone": "9876543210", "id_proof": "1234", "guests": 2, "nights": 1, "advance": 0,
            "id_type": "Aadhaar", "address": "Jhansi, UP",
            "reg": { "gender": "m", "age": 34, "nationality": "", "coming_from": "Jhansi", "going_to": "Kanpur", "purpose": "Business" }
        })).unwrap()).unwrap()
    }

    #[test]
    fn register_lists_check_ins_with_what_is_missing() {
        let mut c = Connection::open_in_memory().unwrap();
        db::migrate_for_tests(&c);
        let stay = room_and_stay(&mut c);
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        let rows = register(&c, &today, &today).unwrap();
        assert_eq!(rows.len(), 1);
        let r = &rows[0];
        assert_eq!((r.stay_id, r.room.as_str(), r.reg.gender.as_str(), r.reg.nationality.as_str(), r.reg.age), (stay, "101", "Male", "Indian", 34));
        assert!(r.missing.is_empty(), "{:?}", r.missing);
        // a foreign guest needs the passport; then Form C still shows visa and arrival as missing
        let mut reg = r.reg.clone();
        reg.nationality = "German".into();
        let bad = edit(&mut c, GuestEdit { stay_id: stay, guest: "Anna Weber".into(), phone: "".into(), id_type: "Passport".into(), id_proof: "".into(), address: "Berlin".into(), reg: reg.clone() });
        assert!(bad.unwrap_err().contains("passport"));
        reg.foreign.passport_no = "c01x00t47".into();
        reg.foreign.dob = "1990-02-30".into(); // not a date: dropped
        edit(&mut c, GuestEdit { stay_id: stay, guest: "Anna Weber".into(), phone: "".into(), id_type: "Passport".into(), id_proof: "C01X00T47".into(), address: "Berlin".into(), reg }).unwrap();
        let r = &register(&c, &today, &today).unwrap()[0];
        assert_eq!((r.guest.as_str(), r.reg.foreign.passport_no.as_str(), r.reg.foreign.dob.as_str()), ("Anna Weber", "C01X00T47", ""));
        assert_eq!(r.missing, vec!["Visa".to_string(), "Arrival in India".to_string()]);
        // nothing on another day
        assert!(register(&c, "2020-01-01", "2020-01-02").unwrap().is_empty());
    }
}
