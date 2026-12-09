// use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
// use std::collections::hash_map::HashMap;
// use std::sync::{LazyLock, RwLock};

// #[derive(Hash, PartialEq, Eq, Clone, Debug)]
// #[allow(dead_code)]
// pub enum IdType {
//     Segments,
//     File,
// }

// static ID_TYPE: LazyLock<RwLock<HashMap<IdType, AtomicU64>>> = LazyLock::new(|| RwLock::new(HashMap::new()));

// pub fn generate_id(id_type: IdType) -> u64 {
//     let map = ID_TYPE.read().unwrap();
//     if let Some(counter) = map.get(&id_type) {
//         return counter.fetch_add(1, Relaxed);
//     }
//     drop(map);
//     let mut map = ID_TYPE.write().unwrap();
//     (*map.entry(id_type.clone()).or_insert_with(|| AtomicU64::new(1))).fetch_add(1, Relaxed)
// }




pub static CHUNK_SIZE: u64 = 33554432;

pub fn get_power_of_two (num: u64) -> u64 {
    get_pw_two_helper(num, 1)
}

fn get_pw_two_helper (num: u64, curr_power_of_two: u64) -> u64 {
    if curr_power_of_two >= num {
        return curr_power_of_two;
    }
    return get_pw_two_helper(num, curr_power_of_two * 2)
}