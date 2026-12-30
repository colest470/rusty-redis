use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use super::zadd::zadd;

pub type SortedSets = Arc<Mutex<HashMap<String, Vec<Vec<String>>>>>;

#[derive(Clone, Copy)]
struct Point {
    longitude: f64,
    latitude: f64,
}

#[derive(Clone, Copy)]
enum Shape {
    Radius(f64),
    Box(f64, f64),
}

#[derive(Clone)]
struct SearchOptions {
    center: Point,
    shape: Shape,
    multiplier: f64,
    ascending: bool,
    descending: bool,
    count: Option<usize>,
    with_distance: bool,
    with_hash: bool,
    with_coordinates: bool,
    store: Option<(String, bool)>,
}

static GEO_MEMBERS: OnceLock<Mutex<HashMap<String, HashMap<String, Point>>>> = OnceLock::new();

fn geo_members() -> &'static Mutex<HashMap<String, HashMap<String, Point>>> {
    GEO_MEMBERS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn bulk(value: &str) -> String {
    format!("${}\r\n{}\r\n", value.len(), value)
}

fn invalid_args(name: &str) -> String {
    format!("-ERR wrong number of arguments for '{name}' command\r\n")
}

fn parse_float(value: &str) -> Result<f64, String> {
    value
        .parse::<f64>()
        .ok()
        .filter(|number| number.is_finite())
        .ok_or_else(|| "ERR value is not a valid float".to_string())
}

fn parse_point(longitude: &str, latitude: &str) -> Result<Point, String> {
    let longitude = parse_float(longitude)?;
    let latitude = parse_float(latitude)?;
    if !(-180.0..=180.0).contains(&longitude) || !(-85.05112878..=85.05112878).contains(&latitude) {
        return Err("ERR invalid longitude,latitude pair".to_string());
    }
    Ok(Point { longitude, latitude })
}

fn geo_score(point: Point) -> u64 {
    let mut longitude_range = (-180.0, 180.0);
    let mut latitude_range = (-85.05112878, 85.05112878);
    let mut score = 0u64;
    for bit in (0..52).rev() {
        if bit % 2 == 1 {
            let midpoint = (longitude_range.0 + longitude_range.1) / 2.0;
            if point.longitude >= midpoint {
                score |= 1u64 << bit;
                longitude_range.0 = midpoint;
            } else {
                longitude_range.1 = midpoint;
            }
        } else {
            let midpoint = (latitude_range.0 + latitude_range.1) / 2.0;
            if point.latitude >= midpoint {
                score |= 1u64 << bit;
                latitude_range.0 = midpoint;
            } else {
                latitude_range.1 = midpoint;
            }
        }
    }
    score
}

fn decode_geo_score(score: u64) -> Point {
    let mut longitude_range = (-180.0, 180.0);
    let mut latitude_range = (-85.05112878, 85.05112878);

    for bit in (0..52).rev() {
        if bit % 2 == 1 {
            let midpoint = (longitude_range.0 + longitude_range.1) / 2.0;
            if score & (1u64 << bit) != 0 {
                longitude_range.0 = midpoint;
            } else {
                longitude_range.1 = midpoint;
            }
        } else {
            let midpoint = (latitude_range.0 + latitude_range.1) / 2.0;
            if score & (1u64 << bit) != 0 {
                latitude_range.0 = midpoint;
            } else {
                latitude_range.1 = midpoint;
            }
        }
    }

    Point {
        longitude: (longitude_range.0 + longitude_range.1) / 2.0,
        latitude: (latitude_range.0 + latitude_range.1) / 2.0,
    }
}

fn geo_hash(point: Point) -> String {
    const ALPHABET: &[u8; 32] = b"0123456789bcdefghjkmnpqrstuvwxyz";
    let score = geo_score(point);
    let mut hash = String::with_capacity(11);
    for character in 0..11 {
        let mut value = 0usize;
        for bit in 0..5 {
            value <<= 1;
            let score_bit = character * 5 + bit;
            if score_bit < 52 && (score & (1u64 << (51 - score_bit))) != 0 {
                value |= 1;
            }
        }
        hash.push(ALPHABET[value] as char);
    }
    hash
}

fn unit_multiplier(unit: &str) -> Result<f64, String> {
    match unit.to_ascii_lowercase().as_str() {
        "m" => Ok(1.0),
        "km" => Ok(1000.0),
        "mi" => Ok(1609.344),
        "ft" => Ok(0.3048),
        _ => Err("ERR unsupported unit provided. please use M, KM, FT, MI".to_string()),
    }
}

fn distance_meters(first: Point, second: Point) -> f64 {
    const EARTH_RADIUS: f64 = 6_372_797.560856;
    let lat1 = first.latitude.to_radians();
    let lat2 = second.latitude.to_radians();
    let delta_lat = lat2 - lat1;
    let delta_lon = (second.longitude - first.longitude).to_radians();
    let haversine = (delta_lat / 2.0).sin().powi(2)
        + lat1.cos() * lat2.cos() * (delta_lon / 2.0).sin().powi(2);
    2.0 * EARTH_RADIUS * haversine.sqrt().atan2((1.0 - haversine).sqrt())
}

fn get_point(key: &str, member: &str) -> Option<Point> {
    geo_members().lock().unwrap().get(key)?.get(member).copied()
}

fn geoadd(args: &[String], sorted_sets: &SortedSets) -> String {
    if args.len() < 5 {
        return invalid_args("geoadd");
    }
    let key = &args[1];
    let mut index = 2;
    let mut nx = false;
    let mut xx = false;
    let mut changed_only = false;
    let mut increment = false;
    while index < args.len() {
        match args[index].to_ascii_uppercase().as_str() {
            "NX" => nx = true,
            "XX" => xx = true,
            "CH" => changed_only = true,
            "INCR" => increment = true,
            _ => break,
        }
        index += 1;
    }
    if nx && xx
        || (args.len() - index) < 3
        || (args.len() - index) % 3 != 0
        || (increment && args.len() - index != 3)
    {
        return invalid_args("geoadd");
    }

    let mut updates = Vec::new();
    for triple in args[index..].chunks(3) {
        let point = match parse_point(&triple[0], &triple[1]) {
            Ok(point) => point,
            Err(error) => return format!("-{error}\r\n"),
        };
        updates.push((point, triple[2].clone()));
    }

    let mut current = geo_members().lock().unwrap().get(key).cloned().unwrap_or_default();
    let mut added = 0usize;
    let mut changed = 0usize;
    for (point, member) in &updates {
        let exists = current.contains_key(member);
        if (nx && exists) || (xx && !exists) {
            if increment {
                return "$-1\r\n".to_string();
            }
            continue;
        }
        if !exists {
            added += 1;
        } else if current.get(member).is_some_and(|old| {
            old.longitude != point.longitude || old.latitude != point.latitude
        }) {
            changed += 1;
        }
        let score = geo_score(*point).to_string();
        let command = vec!["ZADD".to_string(), key.clone(), score, member.clone()];
        let _ = zadd(command, sorted_sets);
        current.insert(member.clone(), decode_geo_score(geo_score(*point)));
        if increment {
            geo_members().lock().unwrap().insert(key.clone(), current);
            return bulk(&geo_score(*point).to_string());
        }
    }

    geo_members().lock().unwrap().insert(key.clone(), current);
    format!(":{}\r\n", if changed_only { added + changed } else { added })
}

fn search_options(
    args: &[String],
    index: usize,
    center: Point,
    has_shape: bool,
    shape: Shape,
) -> Result<SearchOptions, String> {
    let mut options = SearchOptions {
        center,
        shape,
        multiplier: 1.0,
        ascending: false,
        descending: false,
        count: None,
        with_distance: false,
        with_hash: false,
        with_coordinates: false,
        store: None,
    };
    let mut has_shape = has_shape;
    let mut position = index;
    while position < args.len() {
        match args[position].to_ascii_uppercase().as_str() {
            "BYRADIUS" if position + 2 < args.len() => {
                options.multiplier = unit_multiplier(&args[position + 2])?;
                options.shape = Shape::Radius(parse_float(&args[position + 1])? * options.multiplier);
                position += 3;
                has_shape = true;
            }
            "BYBOX" if position + 3 < args.len() => {
                let multiplier = unit_multiplier(&args[position + 3])?;
                options.multiplier = multiplier;
                options.shape = Shape::Box(
                    parse_float(&args[position + 1])? * multiplier,
                    parse_float(&args[position + 2])? * multiplier,
                );
                position += 4;
                has_shape = true;
            }
            "ASC" => {
                options.ascending = true;
                position += 1;
            }
            "DESC" => {
                options.descending = true;
                position += 1;
            }
            "COUNT" if position + 1 < args.len() => {
                options.count = Some(args[position + 1].parse::<usize>().map_err(|_| "ERR value is not an integer or out of range".to_string())?);
                position += 2;
                if args.get(position).is_some_and(|arg| arg.eq_ignore_ascii_case("ANY")) {
                    position += 1;
                }
            }
            "WITHDIST" => {
                options.with_distance = true;
                position += 1;
            }
            "WITHHASH" => {
                options.with_hash = true;
                position += 1;
            }
            "WITHCOORD" => {
                options.with_coordinates = true;
                position += 1;
            }
            "STORE" | "STOREDIST" if position + 1 < args.len() => {
                options.store = Some((args[position + 1].clone(), args[position].eq_ignore_ascii_case("STOREDIST")));
                position += 2;
            }
            _ => return Err("ERR syntax error".to_string()),
        }
    }
    if !has_shape {
        return Err("ERR syntax error".to_string());
    }
    Ok(options)
}

fn search(key: &str, options: SearchOptions) -> Vec<(String, Point, f64)> {
    if !(-180.0..=180.0).contains(&options.center.longitude)
        || !(-85.05112878..=85.05112878).contains(&options.center.latitude)
    {
        return Vec::new();
    }
    let mut results: Vec<_> = geo_members()
        .lock()
        .unwrap()
        .get(key)
        .into_iter()
        .flat_map(|members| members.iter())
        .filter_map(|(member, point)| {
            let distance = distance_meters(options.center, *point);
            let inside = match options.shape {
                Shape::Radius(radius) => distance <= radius,
                Shape::Box(width, height) => {
                    let north_south = distance_meters(
                        options.center,
                        Point { longitude: options.center.longitude, latitude: point.latitude },
                    );
                    let east_west = distance_meters(
                        options.center,
                        Point { longitude: point.longitude, latitude: options.center.latitude },
                    );
                    east_west <= width / 2.0 && north_south <= height / 2.0
                }
            };
            inside.then(|| (member.clone(), *point, distance))
        })
        .collect();

    if options.ascending {
        results.sort_by(|a, b| a.2.total_cmp(&b.2).then_with(|| a.0.cmp(&b.0)));
    } else if options.descending {
        results.sort_by(|a, b| b.2.total_cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
    } else {
        results.sort_by(|a, b| a.0.cmp(&b.0));
    }
    if let Some(count) = options.count {
        results.truncate(count);
    }
    results
}

fn render_search(results: &[(String, Point, f64)], options: SearchOptions) -> String {
    let mut response = format!("*{}\r\n", results.len());
    for (member, point, distance) in results {
        let mut fields = vec![bulk(member)];
        if options.with_distance {
            fields.push(bulk(&format_distance(*distance, options.multiplier)));
        }
        if options.with_hash {
            fields.push(format!(":{}\r\n", geo_score(*point)));
        }
        if options.with_coordinates {
            fields.push(format!("*2\r\n{}{}", bulk(&point.longitude.to_string()), bulk(&point.latitude.to_string())));
        }
        if fields.len() == 1 {
            response.push_str(&fields[0]);
        } else {
            response.push_str(&format!("*{}\r\n{}", fields.len(), fields.concat()));
        }
    }
    response
}

fn format_distance(meters: f64, multiplier: f64) -> String {
    (meters / multiplier).to_string()
}

fn store_results(
    destination: &str,
    results: &[(String, Point, f64)],
    multiplier: f64,
    store_distance: bool,
    sorted_sets: &SortedSets,
) {
    let mut set_entries = Vec::with_capacity(results.len());
    let mut geo_entries = HashMap::with_capacity(results.len());
    for (member, point, distance) in results {
        let score = if store_distance { distance / multiplier } else { geo_score(*point) as f64 };
        set_entries.push(vec![member.clone(), score.to_string()]);
        geo_entries.insert(member.clone(), *point);
    }
    sorted_sets.lock().unwrap().insert(destination.to_string(), set_entries);
    geo_members().lock().unwrap().insert(destination.to_string(), geo_entries);
}

fn parse_search(args: &[String], sorted_sets: &SortedSets) -> Result<(String, SearchOptions), String> {
    let command = args[0].to_ascii_uppercase();
    if command == "GEOSEARCH" || command == "GEOSEARCH_RO" || command == "GEOSEARCHSTORE" {
        let key_index = if command == "GEOSEARCHSTORE" { 2 } else { 1 };
        let key = args.get(key_index).ok_or_else(|| invalid_args(&command))?.clone();
        let mut index = key_index + 1;
        let center = match args.get(index).map(|arg| arg.to_ascii_uppercase()).as_deref() {
            Some("FROMMEMBER") => {
                let member = args.get(index + 1).ok_or_else(|| "ERR syntax error".to_string())?;
                index += 2;
                get_point(&key, member).unwrap_or(Point { longitude: 999.0, latitude: 999.0 })
            }
            Some("FROMLONLAT") if index + 2 < args.len() => {
                let point = parse_point(&args[index + 1], &args[index + 2])?;
                index += 3;
                point
            }
            _ => return Err("ERR syntax error".to_string()),
        };
        let options = search_options(args, index, center, false, Shape::Radius(0.0))?;
        Ok((key, options))
    } else if command == "GEORADIUS" || command == "GEORADIUS_RO" {
        if args.len() < 6 {
            return Err(invalid_args("georadius"));
        }
        let key = args[1].clone();
        let center = parse_point(&args[2], &args[3])?;
        let multiplier = unit_multiplier(&args[5])?;
        let radius = parse_float(&args[4])? * multiplier;
        let mut options = search_options(args, 6, center, true, Shape::Radius(radius))?;
        options.multiplier = multiplier;
        Ok((key, options))
    } else if command == "GEORADIUSBYMEMBER" || command == "GEORADIUSBYMEMBER_RO" {
        if args.len() < 5 {
            return Err(invalid_args("georadiusbymember"));
        }
        let key = args[1].clone();
        let center = get_point(&key, &args[2]).unwrap_or(Point { longitude: 999.0, latitude: 999.0 });
        let multiplier = unit_multiplier(&args[4])?;
        let radius = parse_float(&args[3])? * multiplier;
        let mut options = search_options(args, 5, center, true, Shape::Radius(radius))?;
        options.multiplier = multiplier;
        Ok((key, options))
    } else {
        let _ = sorted_sets;
        Err("ERR syntax error".to_string())
    }
}

fn geodist(args: &[String]) -> String {
    if args.len() < 4 || args.len() > 5 {
        return invalid_args("geodist");
    }
    let multiplier = match args.get(4).map(|unit| unit_multiplier(unit)).transpose() {
        Ok(Some(multiplier)) => multiplier,
        Ok(None) => 1.0,
        Err(error) => return format!("-{error}\r\n"),
    };
    let first = get_point(&args[1], &args[2]);
    let second = get_point(&args[1], &args[3]);
    match (first, second) {
        (Some(first), Some(second)) => bulk(&format_distance(distance_meters(first, second), multiplier)),
        _ => "$-1\r\n".to_string(),
    }
}

fn geopos(args: &[String], sorted_sets: &SortedSets) -> String {
    if args.len() < 3 {
        return invalid_args("geopos");
    }
    let mut response = format!("*{}\r\n", args.len() - 2);
    for member in &args[2..] {
        let point = get_point(&args[1], member).or_else(|| {
            let sorted_sets = sorted_sets.lock().unwrap();
            let score = sorted_sets
                .get(&args[1])?
                .iter()
                .find(|entry| entry.first().is_some_and(|name| name == member))?
                .get(1)?
                .parse::<f64>()
                .ok()?;
            if !score.is_finite() || !(0.0..=(1u64 << 52) as f64).contains(&score) {
                return None;
            }
            Some(decode_geo_score(score as u64))
        });
        if let Some(point) = point {
            response.push_str(&format!("*2\r\n{}{}", bulk(&point.longitude.to_string()), bulk(&point.latitude.to_string())));
        } else {
            response.push_str("*-1\r\n");
        }
    }
    response
}

fn geohash(args: &[String]) -> String {
    if args.len() < 3 {
        return invalid_args("geohash");
    }
    let mut response = format!("*{}\r\n", args.len() - 2);
    for member in &args[2..] {
        if let Some(point) = get_point(&args[1], member) {
            response.push_str(&bulk(&geo_hash(point)));
        } else {
            response.push_str("$-1\r\n");
        }
    }
    response
}

pub fn execute(args: &[String], sorted_sets: &SortedSets) -> Result<String, String> {
    let command = args.first().ok_or_else(|| "ERR empty command".to_string())?.to_ascii_uppercase();
    let response = match command.as_str() {
        "GEOADD" => geoadd(args, sorted_sets),
        "GEODIST" => geodist(args),
        "GEOHASH" => geohash(args),
        "GEOPOS" => geopos(args, sorted_sets),
        "GEOSEARCH" | "GEOSEARCH_RO" | "GEOSEARCHSTORE" | "GEORADIUS" | "GEORADIUS_RO"
        | "GEORADIUSBYMEMBER" | "GEORADIUSBYMEMBER_RO" => {
            let (key, options) = parse_search(args, sorted_sets)?;
            if command == "GEOSEARCHSTORE" {
                if args.len() < 4 {
                    return Err(invalid_args("geosearchstore"));
                }
                let destination = args[1].clone();
                let results = search(&key, options.clone());
                let store_distance = options.store.as_ref().is_some_and(|(_, distance)| *distance);
                store_results(&destination, &results, options.multiplier, store_distance, sorted_sets);
                format!(":{}\r\n", results.len())
            } else {
                let results = search(&key, options.clone());
                if let Some((destination, store_distance)) = &options.store {
                    store_results(destination, &results, options.multiplier, *store_distance, sorted_sets);
                    format!(":{}\r\n", results.len())
                } else {
                    render_search(&results, options)
                }
            }
        }
        _ => return Err("ERR unknown geospatial command".to_string()),
    };
    Ok(response)
}
