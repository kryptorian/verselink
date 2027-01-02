//! A scripted mock journey, so the dashboard can be tried without the game. Frames are JSON in
//! the same shape as real frames (see `json.rs`). Location ids are invented in the style of game
//! record names. Button presses change what the mock ship reports, so the controls respond.
use std::collections::HashMap;

use serde_json::{json, Value};

fn loc(id: &str, name: &str) -> Value {
    json!({ "id": id, "display_name": name })
}

struct Places {
    stanton: Value, pyro: Value, hurston: Value, lorville: Value, crusader: Value, daymar: Value,
    kudre: Value, seraphim: Value, pyro_gate: Value, stanton_gate: Value, terminus: Value, ruin: Value,
    j_hurston: Value, j_crusader: Value, j_uee: Value,
}

fn places() -> Places {
    Places {
        stanton: loc("OOC_Stanton", "Stanton"),
        pyro: loc("OOC_Pyro", "Pyro"),
        hurston: loc("OOC_Stanton_1_Hurston", "Hurston"),
        lorville: loc("LZ_Stanton_1_Lorville", "Lorville"),
        crusader: loc("OOC_Stanton_2_Crusader", "Crusader"),
        daymar: loc("OOC_Stanton_2b_Daymar", "Daymar"),
        kudre: loc("Outpost_Stanton_2b_KudreOre", "Kudre Ore"),
        seraphim: loc("Station_Stanton_2_Seraphim", "Seraphim Station"),
        pyro_gate: loc("Gateway_Stanton_PyroGateway", "Pyro Gateway"),
        stanton_gate: loc("Gateway_Pyro_StantonGateway", "Stanton Gateway"),
        terminus: loc("OOC_Pyro_6_Terminus", "Terminus"),
        ruin: loc("Station_Pyro_6_RuinStation", "Ruin Station"),
        j_hurston: loc("Jurisdiction_HurstonDynamics", "Hurston Dynamics"),
        j_crusader: loc("Jurisdiction_CrusaderIndustries", "Crusader Industries"),
        j_uee: loc("Jurisdiction_UEE", "United Empire of Earth"),
    }
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t.clamp(0.0, 1.0)
}

#[derive(Default, Clone)]
struct ActorOpts {
    jurisdiction: Option<Value>,
    armistice: bool,
    seated: bool,
    op: Option<&'static str>,
}

fn actor(hierarchy: Vec<Value>, o: ActorOpts, now_ms: i64) -> Value {
    let mut state = json!({
        "locomotion": if o.seated { "ACTOR_LOCOMOTION_STATE_SEATED" } else { "ACTOR_LOCOMOTION_STATE_ON_FOOT" },
        "crew_role": if o.seated { "ACTOR_CREW_ROLE_PILOT" } else { "ACTOR_CREW_ROLE_UNSPECIFIED" },
        "seat_name": if o.seated { "Pilot" } else { "" },
        "uec_balance": 184250,
        "location": { "hierarchy": hierarchy, "armistice_zone": o.armistice },
        "crime_stat": 0,
        "player_name": "MockPilot",
        "tracked_contract": {
            "revision": 3,
            "details": {
                "contract_id": "mock_haul_01", "title": "Hauling: Lorville to Ruin Station", "giver_name": "Covalex Shipping",
                "current_objective": { "text": "Deliver 12/32 SCU of Medical Supplies to Ruin Station" },
                "objectives_completed": 1, "objectives_total": 3, "ends_at_unix_ms": now_ms + 2 * 3600 * 1000
            }
        }
    });
    if o.seated {
        state["operator_mode"] = json!(o.op.unwrap_or("ACTOR_OPERATOR_MODE_FLIGHT"));
    }
    if let Some(j) = o.jurisdiction {
        state["location"]["jurisdiction"] = j;
    }
    let g = |v: f64, m: f64| json!({ "current": v, "max": m });
    json!({
        "vitals": {
            "health": g(100.0, 100.0), "oxygen": g(98.0, 100.0), "hunger": g(80.0, 100.0), "thirst": g(75.0, 100.0),
            "body_temperature": g(37.0, 40.0), "heart_rate": if o.seated { 78.0 } else { 72.0 }, "gravity": 1.0, "pressure": 1.0, "intoxication_level": 0
        },
        "state": state,
        "environment": { "external_temperature": 21.0, "ambient_radiation_rate": 0.0, "breathable_atmosphere": true }
    })
}

const NOMINAL: &str = "ANNUNCIATOR_STATE_NOMINAL";
const OFF: &str = "ANNUNCIATOR_STATE_OFF";

fn avail(active: bool) -> Value {
    json!({ "enabled": true, "active": active })
}

#[derive(Default, Clone)]
struct VehOpts {
    speed: f64,
    altitude: Option<f64>,
    radar: f64,
    heading: f64,
    landed: bool,
    qt: Option<Value>,
    damaged: bool,
    /// Quantum fuel (0..1); drains during jumps in the demo.
    qfuel: Option<f64>,
}

fn vehicle(o: VehOpts) -> Value {
    let in_qt = o.qt.as_ref().map(|q| q["state"] == "QUANTUM_TRAVEL_STATE_TRAVELING").unwrap_or(false);
    let mut instruments = json!({
        "speed": o.speed, "hydrogen_fuel": 0.86, "quantum_fuel": o.qfuel.unwrap_or(0.72), "radar_altitude": o.radar,
        "vertical_speed_indicator": 0.0,
        "atmospheric_density": if o.altitude.map(|a| a < 30000.0).unwrap_or(false) { 1.0 } else { 0.0 },
        "heading": if o.heading == 0.0 { 90.0 } else { o.heading }
    });
    if let Some(a) = o.altitude {
        instruments["altitude"] = json!(a);
    }
    let mut state = json!({
        "name": "Drake Cutlass Black", "class_name": "DRAK_Cutlass_Black", "manufacturer": "Drake Interplanetary",
        "type": "VEHICLE_TYPE_SPACESHIP", "lights_enabled": false,
        "doors": { "open_state": "DOOR_OPEN_STATE_CLOSED", "lock_state": "DOOR_LOCK_STATE_UNLOCKED" },
        "flight": {
            "settings": {
                "ifcs_coupled": avail(true), "ifcs_esp": avail(false), "ifcs_gravity_compensation": avail(true), "ifcs_g_safe": avail(true),
                "ifcs_cruise_mode": avail(false), "ifcs_spacebreak_enables_boost": false, "ifcs_speed_limiter": avail(true),
                "ifcs_proximity_assist": avail(true), "ifcs_proximity_assist_landing": avail(true), "ifcs_stability": avail(true), "ifcs_core": avail(true),
                "advanced_hud_enabled_scm": true, "advanced_hud_enabled_nav": true, "advanced_hud_labels": true, "course_prediction": true,
                "ifcs_wind_compensation": { "enabled": false, "active": false }, "ifcs_g_safe_disabled_by_boost": false,
                "ifcs_command_behaviour": avail(false), "flight_light_amplification": false
            },
            "state": {
                "is_landed": o.landed,
                "gear": if o.landed { "VEHICLE_COMPONENT_DEPLOYMENT_STATE_DEPLOYED" } else { "VEHICLE_COMPONENT_DEPLOYMENT_STATE_RETRACTED" }
            },
            "instruments": instruments
        },
        "health": if o.damaged { 0.71 } else { 0.93 },
        "shields": if o.damaged { json!({ "level": 0.55, "faces": [0.31, 0.79, 0.18, 0.66] }) }
                   else if in_qt { json!({ "level": 1.0, "faces": [1.0, 1.0, 1.0, 1.0] }) }
                   else { json!({ "level": 0.88, "faces": [0.92, 0.84, 0.9, 0.88] }) },
        "power": { "powerplants": true, "engines": true, "weapons": !in_qt, "coolers": true, "life_support": true,
                   "gravity_generators": true, "sensors": true, "shield_generators": true, "shield_emitters": true },
        "annunciators": {
            "pwr": NOMINAL, "wpn": if in_qt { OFF } else { NOMINAL },
            "thr": if o.damaged { "ANNUNCIATOR_STATE_MINOR_FLASHING" } else { NOMINAL },
            "shld": if o.damaged { "ANNUNCIATOR_STATE_MINOR_ON" } else { NOMINAL },
            "cool": if in_qt { "ANNUNCIATOR_STATE_MINOR_ON" } else { NOMINAL }, "qdrv": NOMINAL, "radr": NOMINAL,
            "prox": OFF, "hit": if o.damaged { "ANNUNCIATOR_STATE_MAJOR_FLASHING" } else { OFF }, "misl": OFF
        },
        "master_mode": { "mode": if o.qt.is_some() && !o.damaged { "VEHICLE_MASTER_MODE_NAVIGATION" } else { "VEHICLE_MASTER_MODE_SCM" }, "spooled": true }
    });
    if let Some(q) = o.qt {
        state["quantum_travel"] = q;
    }
    json!({ "state": state })
}

fn qt_idle() -> Value {
    json!({ "state": "QUANTUM_TRAVEL_STATE_IDLE", "spool_ratio": 1.0, "calibration_ratio": 0.0 })
}
fn qt_aligning(dest: &Value, t: f64) -> Value {
    json!({ "state": "QUANTUM_TRAVEL_STATE_ALIGNING", "spool_ratio": (t * 2.0).min(1.0), "calibration_ratio": t, "destination": dest })
}
fn qt_traveling(dest: &Value, t: f64, total_m: f64, total_s: f64) -> Value {
    // Ease in and out, like a real jump: slow start, fast middle, slow arrival.
    let eased = (1.0 - (std::f64::consts::PI * t).cos()) / 2.0;
    json!({ "state": "QUANTUM_TRAVEL_STATE_TRAVELING", "spool_ratio": 1.0, "calibration_ratio": 1.0, "destination": dest,
            "remaining_distance_m": total_m * (1.0 - eased), "eta_seconds": total_s * (1.0 - t) })
}
fn qt_cooldown() -> Value {
    json!({ "state": "QUANTUM_TRAVEL_STATE_COOLDOWN", "spool_ratio": 0.0, "calibration_ratio": 0.0 })
}

/// The last fight of the journey: hits, a missile, shields and hull going, then into the ground.
/// `t` runs 0..1 over FIGHT_S seconds.
const FIGHT_S: f64 = 44.0;
fn fight(t: f64) -> Value {
    let s = t * FIGHT_S;
    let under_fire = s > 9.0 && (s % 7.0) < 4.5;
    let turn = (s * 0.8).sin();
    let front = lerp(0.95, 0.0, (s - 9.0) / 16.0);
    let back = lerp(1.0, 0.0, (s - 14.0) / 17.0);
    let (left, right) = (lerp(0.9, 0.0, (s - 12.0) / 15.0), lerp(0.92, 0.0, (s - 16.0) / 13.0));
    let hull = lerp(lerp(0.93, 0.62, (s - 26.0) / 9.0), 0.24, (s - 35.0) / 7.0);
    let falling = s > 34.0;
    let height = if falling { lerp(1900.0, 12.0, (s - 34.0) / (FIGHT_S - 34.0)) } else { 1900.0 + 260.0 * (s * 0.3).sin() };
    let speed = if falling { lerp(210.0, 330.0, (s - 34.0) / 8.0) } else { 215.0 + 75.0 * turn };
    let mut v = vehicle(VehOpts { speed, altitude: Some(height + 240.0), radar: height, heading: (200.0 + 80.0 * (s * 0.22).sin()).rem_euclid(360.0), ..Default::default() });
    let st = &mut v["state"];
    let g = if s < 6.0 { 1.0 + 0.4 * turn.abs() } else if falling { 2.5 + 1.5 * turn.abs() } else { 1.5 + 5.2 * turn.abs() };
    st["flight"]["instruments"]["g_meter"] = json!({ "current": g, "max": if s < 6.0 { 1.4 } else { 6.7 } });
    st["flight"]["instruments"]["vertical_speed_indicator"] = json!(if falling { -188.0 } else { 78.0 * (s * 0.3).cos() });
    st["flight"]["instruments"]["boost"] = json!({ "engaged": under_fire, "output": 0.8, "reserves": lerp(1.0, 0.1, (s - 9.0) / 20.0), "critical": s > 31.0 });
    st["health"] = json!(hull);
    st["shields"] = json!({ "level": (front + back + left + right) / 4.0, "faces": [front, back, left, right] });
    let a = &mut st["annunciators"];
    if under_fire { a["hit"] = json!("ANNUNCIATOR_STATE_MAJOR_FLASHING"); }
    if s > 29.0 && s < 34.0 { a["misl"] = json!("ANNUNCIATOR_STATE_MAJOR_FLASHING"); }
    if s > 20.0 { a["shld"] = json!(if s > 28.0 { "ANNUNCIATOR_STATE_MAJOR_ON" } else { "ANNUNCIATOR_STATE_MINOR_ON" }); }
    if s > 34.5 { a["thr"] = json!("ANNUNCIATOR_STATE_MAJOR_FLASHING"); }
    if s > 36.0 { a["pwr"] = json!("ANNUNCIATOR_STATE_MINOR_FLASHING"); }
    if height < 600.0 { a["prox"] = json!("ANNUNCIATOR_STATE_MAJOR_FLASHING"); }
    v
}

type Seg = (f64, Box<dyn Fn(f64, i64) -> (Value, Option<Value>) + Send + Sync>);

fn seg(secs: f64, f: impl Fn(f64, i64) -> (Value, Option<Value>) + Send + Sync + 'static) -> Seg {
    (secs, Box::new(f))
}

fn travel(from: Vec<Value>, dest: Value, gm: f64, secs: f64) -> Vec<Seg> {
    let qn = Some("ACTOR_OPERATOR_MODE_QUANTUM_NAVIGATION");
    let (from2, dest2) = (from.clone(), dest.clone());
    vec![
        seg(8.0, move |t, now| {
            (actor(from.clone(), ActorOpts { seated: true, op: qn, ..Default::default() }, now),
             Some(vehicle(VehOpts { speed: 120.0, qt: Some(qt_aligning(&dest, t)), ..Default::default() })))
        }),
        seg(secs, move |t, now| {
            (actor(vec![from2[0].clone()], ActorOpts { seated: true, op: qn, ..Default::default() }, now),
             Some(vehicle(VehOpts { speed: lerp(0.0, 0.2 * 299_792_458.0, (std::f64::consts::PI * t).sin()), qt: Some(qt_traveling(&dest2, t, gm * 1e9, secs * 12.0)), qfuel: Some(0.72 - 0.0015 * gm * t), ..Default::default() })))
        }),
    ]
}

fn segments() -> Vec<Seg> {
    let p = places();
    let mut v: Vec<Seg> = Vec::new();
    let lorville = vec![p.stanton.clone(), p.hurston.clone(), p.lorville.clone()];
    let hur_orbit = vec![p.stanton.clone(), p.hurston.clone()];
    let jh = p.j_hurston.clone();
    let jc = p.j_crusader.clone();
    {
        let (l, j) = (lorville.clone(), jh.clone());
        v.push(seg(14.0, move |_, now| (actor(l.clone(), ActorOpts { jurisdiction: Some(j.clone()), armistice: true, ..Default::default() }, now), None)));
    }
    {
        let (l, j) = (lorville.clone(), jh.clone());
        v.push(seg(6.0, move |_, now| {
            (actor(l.clone(), ActorOpts { jurisdiction: Some(j.clone()), armistice: true, seated: true, ..Default::default() }, now),
             Some(vehicle(VehOpts { landed: true, altitude: Some(1100.0), radar: 1.0, qt: Some(qt_idle()), ..Default::default() })))
        }));
    }
    {
        let (l, o, j) = (lorville.clone(), hur_orbit.clone(), jh.clone());
        v.push(seg(16.0, move |t, now| {
            (actor(if t < 0.4 { l.clone() } else { o.clone() }, ActorOpts { jurisdiction: Some(j.clone()), armistice: t < 0.3, seated: true, ..Default::default() }, now),
             Some(vehicle(VehOpts { speed: lerp(20.0, 1100.0, t), altitude: Some(lerp(1100.0, 90000.0, t)), radar: lerp(5.0, 88000.0, t), heading: lerp(90.0, 140.0, t), qt: Some(qt_idle()), ..Default::default() })))
        }));
    }
    v.extend(travel(hur_orbit.clone(), p.daymar.clone(), 31.9, 26.0));
    let daymar = vec![p.stanton.clone(), p.crusader.clone(), p.daymar.clone()];
    let kudre = vec![p.stanton.clone(), p.crusader.clone(), p.daymar.clone(), p.kudre.clone()];
    {
        let (d, j) = (daymar.clone(), jc.clone());
        v.push(seg(6.0, move |_, now| {
            (actor(d.clone(), ActorOpts { jurisdiction: Some(j.clone()), seated: true, ..Default::default() }, now),
             Some(vehicle(VehOpts { speed: 300.0, altitude: Some(60000.0), radar: 60000.0, qt: Some(qt_cooldown()), ..Default::default() })))
        }));
    }
    {
        let (d, k, j) = (daymar.clone(), kudre.clone(), jc.clone());
        v.push(seg(14.0, move |t, now| {
            let op = if t < 0.5 { "ACTOR_OPERATOR_MODE_COMBAT" } else { "ACTOR_OPERATOR_MODE_SCANNING" };
            (actor(if t > 0.6 { k.clone() } else { d.clone() }, ActorOpts { jurisdiction: Some(j.clone()), seated: true, op: Some(op), ..Default::default() }, now),
             Some(vehicle(VehOpts { speed: lerp(300.0, 0.0, t), altitude: Some(lerp(60000.0, 400.0, t)), radar: lerp(60000.0, 0.0, t), heading: lerp(200.0, 250.0, t), landed: t > 0.95, qt: Some(qt_idle()), damaged: true, qfuel: None })))
        }));
    }
    {
        let (k, j) = (kudre.clone(), jc.clone());
        v.push(seg(14.0, move |_, now| (actor(k.clone(), ActorOpts { jurisdiction: Some(j.clone()), ..Default::default() }, now), None)));
    }
    {
        let (d, j) = (daymar.clone(), jc.clone());
        v.push(seg(8.0, move |t, now| {
            (actor(d.clone(), ActorOpts { jurisdiction: Some(j.clone()), seated: true, ..Default::default() }, now),
             Some(vehicle(VehOpts { speed: lerp(0.0, 900.0, t), altitude: Some(lerp(400.0, 70000.0, t)), radar: lerp(0.0, 70000.0, t), qt: Some(qt_idle()), ..Default::default() })))
        }));
    }
    v.extend(travel(daymar.clone(), p.seraphim.clone(), 0.32, 12.0));
    {
        let (s, j) = (vec![p.stanton.clone(), p.crusader.clone(), p.seraphim.clone()], jc.clone());
        v.push(seg(16.0, move |_, now| (actor(s.clone(), ActorOpts { jurisdiction: Some(j.clone()), armistice: true, ..Default::default() }, now), None)));
    }
    v.extend(travel(vec![p.stanton.clone(), p.crusader.clone()], p.pyro_gate.clone(), 24.5, 24.0));
    {
        let (g, j) = (vec![p.stanton.clone(), p.pyro_gate.clone()], p.j_uee.clone());
        v.push(seg(10.0, move |_, now| {
            (actor(g.clone(), ActorOpts { jurisdiction: Some(j.clone()), armistice: true, seated: true, ..Default::default() }, now),
             Some(vehicle(VehOpts { speed: 80.0, qt: Some(qt_cooldown()), ..Default::default() })))
        }));
    }
    // Jump tunnel: location unknown
    v.push(seg(8.0, |_, now| (actor(vec![], ActorOpts { seated: true, ..Default::default() }, now), Some(vehicle(VehOpts { speed: 2000.0, qt: Some(qt_idle()), ..Default::default() })))));
    let sg = vec![p.pyro.clone(), p.stanton_gate.clone()];
    {
        let g = sg.clone();
        v.push(seg(10.0, move |_, now| (actor(g.clone(), ActorOpts { seated: true, ..Default::default() }, now), Some(vehicle(VehOpts { speed: 80.0, qt: Some(qt_idle()), ..Default::default() })))));
    }
    v.extend(travel(sg, p.ruin.clone(), 18.2, 22.0));
    {
        let r = vec![p.pyro.clone(), p.terminus.clone(), p.ruin.clone()];
        v.push(seg(20.0, move |t, now| {
            let mut a = actor(r.clone(), ActorOpts { armistice: true, ..Default::default() }, now);
            if t > 0.5 {
                delivered(&mut a);
            }
            (a, None)
        }));
    }
    // Take off from Terminus with a door open, a fight, the crash, and back in a bed at Ruin Station.
    let ground = vec![p.pyro.clone(), p.terminus.clone()];
    {
        let g = ground.clone();
        v.push(seg(LAST_TAKEOFF_S, move |t, now| {
            let mut a = actor(g.clone(), ActorOpts { seated: true, ..Default::default() }, now);
            paid(&mut a);
            let up = ((t - 0.4) / 0.6).max(0.0);
            let mut veh = vehicle(VehOpts { landed: t < 0.4, speed: 200.0 * up, altitude: Some(241.0 + 1660.0 * up), radar: 1.0 + 1660.0 * up, heading: 200.0, ..Default::default() });
            veh["state"]["flight"]["instruments"]["g_meter"] = json!({ "current": 1.0 + up * 0.4, "max": 1.4 });
            if t < 0.55 {
                veh["state"]["doors"]["open_state"] = json!("DOOR_OPEN_STATE_OPENED");
            }
            (a, Some(veh))
        }));
    }
    {
        let g = ground.clone();
        v.push(seg(FIGHT_S, move |t, now| {
            let mut a = actor(g.clone(), ActorOpts { seated: true, op: Some("ACTOR_OPERATOR_MODE_COMBAT"), ..Default::default() }, now);
            paid(&mut a);
            (a, Some(fight(t)))
        }));
    }
    {
        let g = ground;
        v.push(seg(DEAD_S, move |_, now| {
            let mut a = actor(g.clone(), ActorOpts::default(), now);
            paid(&mut a);
            a["vitals"]["health"]["current"] = json!(0.0);
            a["vitals"]["heart_rate"] = json!(0.0);
            (a, None)
        }));
    }
    {
        let r = vec![p.pyro.clone(), p.terminus.clone(), p.ruin.clone()];
        v.push(seg(8.0, move |_, now| {
            let mut a = actor(r.clone(), ActorOpts { armistice: true, ..Default::default() }, now);
            paid(&mut a);
            (a, None)
        }));
    }
    v
}
const DEAD_S: f64 = 10.0;
const LAST_TAKEOFF_S: f64 = 16.0;

/// The demo's hauling contract is finished, and paid.
fn delivered(a: &mut Value) {
    a["state"]["tracked_contract"]["details"]["objectives_completed"] = json!(3);
    a["state"]["uec_balance"] = json!(232_250);
}
fn paid(a: &mut Value) {
    delivered(a);
    a["state"].as_object_mut().unwrap().remove("tracked_contract");
}

fn weapons_frame(powered: bool) -> Value {
    let w = |name: &str| json!({ "name": name, "is_powered": powered, "ready_to_fire": powered, "contained_in_preset": true });
    json!({
        "settings": { "fallback_convergence_distance": true, "magnified_ui": false, "precision_lines": true, "staggered_fire": false,
                      "use_lag_pips": true, "use_single_pips": false, "use_fading_pips": true, "gimbals_locked": false },
        "preset_index": 0, "preset_name": "All Weapons",
        "weapons": [w("CF-337 Panther Repeater"), w("CF-337 Panther Repeater"), w("Mantis GT-220 Gatling"), w("Mantis GT-220 Gatling"),
                    w("MSD-423 Missile Rack"), w("MSD-423 Missile Rack"), w("MSD-423 Missile Rack"), w("MSD-423 Missile Rack"),
                    w("MSD-442 Missile Rack"), w("MSD-442 Missile Rack")],
        "countermeasures": [{ "type": "COUNTERMEASURE_TYPE_DECOY", "amount": 24 }, { "type": "COUNTERMEASURE_TYPE_NOISE", "amount": 16 }]
    })
}

/// The documented actions the mock offers, with their categories.
pub const ACTIONS: &[(&str, &str)] = &[
    ("v_toggle_all_doors", "spaceship_general"), ("v_toggle_all_doorlocks", "spaceship_general"), ("v_toggle_landing_system", "spaceship_general"),
    ("v_master_mode_set_scm", "spaceship_general"), ("v_master_mode_set_stealth", "spaceship_general"), ("v_operator_mode_cycle_forward", "spaceship_general"),
    ("v_flight_advanced_hud_toggle", "spaceship_general"), ("v_light_amplification_toggle", "spaceship_general"),
    // Not in the documentation: whether the real game offers it is only known there (landing.rs).
    ("v_atc_request", "spaceship_general"),
    ("v_lights", "lights_controller"), ("v_invoke_ping", "spaceship_radar"),
    ("v_power_toggle", "spaceship_power"), ("v_power_toggle_thrusters", "spaceship_power"), ("v_power_toggle_weapons", "spaceship_power"), ("v_power_toggle_shields", "spaceship_power"),
    ("v_ifcs_vector_decoupling_toggle", "spaceship_movement"), ("v_ifcs_throttle_swap_mode", "spaceship_movement"), ("v_ifcs_speed_limiter_toggle", "spaceship_movement"),
    ("v_ifcs_toggle_gforce_safety", "spaceship_movement"), ("v_ifcs_gravity_compensation_toggle", "spaceship_movement"), ("v_ifcs_proximity_assist_toggle", "spaceship_movement"),
    ("v_ifcs_stability_toggle", "spaceship_movement"), ("v_ifcs_toggle_esp", "spaceship_movement"), ("v_ifcs_wind_compensation_toggle", "spaceship_movement"),
    ("v_ifcs_command_toggle", "spaceship_movement"), ("v_ifcs_core_toggle", "spaceship_movement"), ("v_ifcs_reset_gmeter_max", "spaceship_movement"),
    ("v_weapon_gimbals_state_toggle", "spaceship_weapons"), ("v_weapon_staggered_fire_toggle", "spaceship_weapons"), ("v_weapon_pip_prec_line_toggle", "spaceship_weapons"),
    ("v_weapon_pip_combination_type_toggle", "spaceship_weapons"), ("v_weapon_pip_toggle_lead_lag", "spaceship_weapons"), ("v_weapon_pip_fade_toggle", "spaceship_weapons"),
    ("v_weapon_ui_scale_toggle", "spaceship_weapons"),
    // The names as the player's game lists them ("Emote agree"); the category is a guess.
    ("emote_agree", "player_emotes"), ("emote_angry", "player_emotes"), ("emote_atease", "player_emotes"), ("emote_attention", "player_emotes"), ("emote_bow", "player_emotes"),
    ("emote_cheer", "player_emotes"), ("emote_clap", "player_emotes"), ("emote_come", "player_emotes"), ("emote_disagree", "player_emotes"), ("emote_greet", "player_emotes"),
    ("emote_laugh", "player_emotes"), ("emote_salute", "player_emotes"), ("emote_threaten", "player_emotes"), ("emote_wait", "player_emotes"),
];

/// Settings that mock presses flip: action -> (weapons settings?, key)
fn setting_for(action: &str) -> Option<(bool, &'static str)> {
    Some(match action {
        "v_ifcs_vector_decoupling_toggle" => (false, "ifcs_coupled"),
        "v_ifcs_throttle_swap_mode" => (false, "ifcs_cruise_mode"),
        "v_ifcs_speed_limiter_toggle" => (false, "ifcs_speed_limiter"),
        "v_ifcs_toggle_gforce_safety" => (false, "ifcs_g_safe"),
        "v_ifcs_gravity_compensation_toggle" => (false, "ifcs_gravity_compensation"),
        "v_ifcs_proximity_assist_toggle" => (false, "ifcs_proximity_assist"),
        "v_ifcs_stability_toggle" => (false, "ifcs_stability"),
        "v_ifcs_toggle_esp" => (false, "ifcs_esp"),
        "v_ifcs_wind_compensation_toggle" => (false, "ifcs_wind_compensation"),
        "v_ifcs_command_toggle" => (false, "ifcs_command_behaviour"),
        "v_ifcs_core_toggle" => (false, "ifcs_core"),
        "v_light_amplification_toggle" => (false, "flight_light_amplification"),
        "v_flight_advanced_hud_toggle" => (false, "advanced_hud_enabled_scm"),
        "v_weapon_gimbals_state_toggle" => (true, "gimbals_locked"),
        "v_weapon_staggered_fire_toggle" => (true, "staggered_fire"),
        "v_weapon_pip_prec_line_toggle" => (true, "precision_lines"),
        "v_weapon_pip_combination_type_toggle" => (true, "use_single_pips"),
        "v_weapon_pip_toggle_lead_lag" => (true, "use_lag_pips"),
        "v_weapon_pip_fade_toggle" => (true, "use_fading_pips"),
        "v_weapon_ui_scale_toggle" => (true, "magnified_ui"),
        _ => return None,
    })
}

/// What mock button presses have changed.
#[derive(Default)]
pub struct MockShip {
    doors_open: Option<bool>,
    locked: Option<bool>,
    lights: Option<bool>,
    gear: Option<bool>,
    all_off: bool,
    engines_off: bool,
    weapons_off: bool,
    shields_off: bool,
    master: Option<&'static str>,
    flips: HashMap<&'static str, bool>,
}

impl MockShip {
    /// Applies one press. Returns false for an action the mock doesn't know.
    pub fn press(&mut self, action: &str, current: Option<&Value>) -> bool {
        let flip = |o: &mut Option<bool>| *o = Some(!o.unwrap_or(false));
        match action {
            "v_toggle_all_doors" => flip(&mut self.doors_open),
            "v_toggle_all_doorlocks" => flip(&mut self.locked),
            "v_lights" => flip(&mut self.lights),
            "v_toggle_landing_system" => {
                let now_down = current
                    .and_then(|f| f.pointer("/vehicle/state/flight/state/gear"))
                    .and_then(Value::as_str)
                    .map(|g| g.ends_with("DEPLOYED"))
                    .unwrap_or(false);
                self.gear = Some(!now_down);
            }
            "v_power_toggle" => self.all_off = !self.all_off,
            "v_power_toggle_thrusters" => self.engines_off = !self.engines_off,
            "v_power_toggle_weapons" => self.weapons_off = !self.weapons_off,
            "v_power_toggle_shields" => self.shields_off = !self.shields_off,
            "v_master_mode_set_scm" => self.master = Some("VEHICLE_MASTER_MODE_SCM"),
            "v_master_mode_set_stealth" => self.master = Some("VEHICLE_MASTER_MODE_STEALTH"),
            a if setting_for(a).is_some() => {
                let key = ACTIONS.iter().find(|(n, _)| *n == a).map(|(n, _)| *n).unwrap();
                let e = self.flips.entry(key).or_insert(false);
                *e = !*e;
            }
            a => return ACTIONS.iter().any(|(n, _)| *n == a),
        }
        true
    }

    fn apply(&self, frame: &mut Value) {
        let Some(v) = frame.pointer_mut("/vehicle/state") else { return };
        if self.doors_open.is_some() || self.locked.is_some() {
            v["doors"] = json!({
                "open_state": if self.doors_open == Some(true) { "DOOR_OPEN_STATE_OPENED" } else { "DOOR_OPEN_STATE_CLOSED" },
                "lock_state": if self.locked == Some(true) { "DOOR_LOCK_STATE_LOCKED" } else { "DOOR_LOCK_STATE_UNLOCKED" }
            });
        }
        if let Some(l) = self.lights {
            v["lights_enabled"] = json!(l);
        }
        if let Some(g) = self.gear {
            v["flight"]["state"]["gear"] = json!(if g { "VEHICLE_COMPONENT_DEPLOYMENT_STATE_DEPLOYED" } else { "VEHICLE_COMPONENT_DEPLOYMENT_STATE_RETRACTED" });
        }
        if self.engines_off { v["power"]["engines"] = json!(false); }
        if self.weapons_off { v["power"]["weapons"] = json!(false); v["annunciators"]["wpn"] = json!(OFF); }
        if self.shields_off {
            v["power"]["shield_generators"] = json!(false);
            v["power"]["shield_emitters"] = json!(false);
            v["shields"] = json!({ "level": 0.0, "faces": [0.0, 0.0, 0.0, 0.0] });
            v["annunciators"]["shld"] = json!(OFF);
        }
        if self.all_off {
            if let Some(p) = v["power"].as_object_mut() {
                for val in p.values_mut() { *val = json!(false); }
            }
        }
        if let Some(m) = self.master { v["master_mode"] = json!({ "mode": m, "spooled": true }); }
        for (action, on) in &self.flips {
            if !on { continue; }
            let (weapons, key) = setting_for(action).unwrap();
            let target = if weapons { frame.pointer_mut("/weapons/settings") } else { frame.pointer_mut("/vehicle/state/flight/settings") };
            let Some(s) = target else { continue };
            match &mut s[key] {
                Value::Bool(b) => *b = !*b,
                Value::Object(o) => { let a = o.get("active").and_then(Value::as_bool).unwrap_or(false); o.insert("active".into(), json!(!a)); }
                _ => {}
            }
        }
    }
}

/// Performance figures as Game Telemetry Debug Info reports them, refreshed once a second.
fn debug_info(ms: f64, now_ms: i64, busy: bool) -> Value {
    let sec = (ms / 1000.0).floor();
    let wobble = (sec * 0.7).sin();
    let fps = if busy { 48.0 + 6.0 * wobble } else { 72.0 + 8.0 * wobble };
    json!({
        "fps": fps, "frame_time_ms": 1000.0 / fps, "main_thread_ms": 9.5 + wobble, "render_thread_ms": 7.2, "gpu_ms": 11.0 + wobble,
        "vram": { "used_mb": 9120 + (sec as u32 % 40) * 8, "budget_mb": 11800 },
        "network": { "ping_ms": 38.0 + 6.0 * (sec * 1.3).cos(), "packet_loss_percent": 0.0, "bits_per_second_in": 410000, "bits_per_second_out": 96000 },
        "server": { "fps": 21.0 + 4.0 * wobble, "min_frame_time_ms": 33.0, "max_frame_time_ms": 120.0, "hitch_count": (sec / 40.0) as u32 },
        "universe_time_unix_ms": now_ms - (now_ms % 1000) + (sec as i64) * 1000,
        "shard_id": "pub_euw1b_mock_042", "shard_name": "EU West 042"
    })
}

/// The looping journey.
pub struct Journey {
    segs: Vec<Seg>,
    starts: Vec<f64>,
    pub duration_ms: f64,
    /// When the demo pilot dies and comes back.
    pub death_ms: f64,
    respawn_ms: f64,
}

impl Default for Journey {
    fn default() -> Self {
        Self::new()
    }
}

impl Journey {
    pub fn new() -> Self {
        let segs = segments();
        let mut starts = Vec::new();
        let mut total = 0.0;
        for (secs, _) in &segs {
            starts.push(total);
            total += secs * 1000.0;
        }
        let respawn_ms = *starts.last().unwrap();
        Self { segs, starts, duration_ms: total, death_ms: respawn_ms - DEAD_S * 1000.0, respawn_ms }
    }

    /// Where the calm part of the journey ends and the last flight (the fight and crash) begins.
    pub fn trip_ms(&self) -> f64 {
        self.death_ms - (LAST_TAKEOFF_S + FIGHT_S) * 1000.0
    }

    /// The frame `ms` milliseconds into the loop, with the mock ship's button state applied.
    pub fn frame_at(&self, ms: f64, now_ms: i64, ship: &MockShip) -> Value {
        let ms = ms.rem_euclid(self.duration_ms);
        let i = self.starts.iter().rposition(|s| *s <= ms).unwrap_or(0);
        let (secs, f) = &self.segs[i];
        let t = (ms - self.starts[i]) / (secs * 1000.0);
        let (mut actor, veh) = f(t, now_ms);
        // Slow drain so the vitals page can estimate time to empty; stress during the attack on Daymar.
        actor["vitals"]["hunger"]["current"] = json!((80.0 - ms / 1000.0 * 0.08).max(0.0));
        actor["vitals"]["thirst"]["current"] = json!((72.0 - ms / 1000.0 * 0.15).max(0.0));
        let since = |at: f64| (0.0..50.0).contains(&(ms - at));
        let events = if since(self.death_ms) { vec![json!({ "type": "GAME_EVENT_TYPE_ACTOR_DEAD" })] } else if since(self.respawn_ms) { vec![json!({ "type": "GAME_EVENT_TYPE_ACTOR_RESPAWN" })] } else { vec![] };
        let damaged = veh.as_ref().and_then(|v| v.pointer("/state/health")).and_then(Value::as_f64).map(|h| h < 0.8).unwrap_or(false);
        if damaged {
            actor["vitals"]["heart_rate"] = json!(124.0);
            actor["vitals"]["health"]["current"] = json!(84.0);
        }
        let seated = actor["state"]["locomotion"] == "ACTOR_LOCOMOTION_STATE_SEATED";
        let mut frame = json!({
            "game": { "state": "GAME_STATE_IN_GAME", "menu_open": false, "game_mode": "SC_Default", "debug": debug_info(ms, now_ms, damaged) },
            "actor": actor,
            "events": { "events": events }
        });
        if let Some(v) = veh {
            let powered = v.pointer("/state/power/weapons").and_then(Value::as_bool).unwrap_or(true);
            if seated {
                frame["weapons"] = weapons_frame(powered);
            }
            frame["vehicle"] = v;
        }
        ship.apply(&mut frame);
        frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_mock_frame_is_a_valid_telemetry_frame() {
        let j = Journey::new();
        let ship = MockShip::default();
        let mut ms = 0.0;
        while ms < j.duration_ms {
            let f = j.frame_at(ms, 0, &ship);
            crate::json::json_to_frame_bytes(&f).unwrap_or_else(|e| panic!("frame at {ms} ms doesn't fit the schema: {e}"));
            ms += 1000.0;
        }
    }

    #[test]
    fn presses_change_the_mock_ship() {
        let j = Journey::new();
        let mut ship = MockShip::default();
        let before = j.frame_at(25_000.0, 0, &ship);
        assert!(ship.press("v_toggle_all_doors", Some(&before)));
        assert!(ship.press("v_ifcs_toggle_esp", Some(&before)));
        assert!(!ship.press("v_self_destruct", Some(&before)));
        let after = j.frame_at(25_000.0, 0, &ship);
        assert_eq!(after.pointer("/vehicle/state/doors/open_state").unwrap(), "DOOR_OPEN_STATE_OPENED");
        assert_eq!(after.pointer("/vehicle/state/flight/settings/ifcs_esp/active").unwrap(), true);
    }
}
