use super::*;

fn generate(landscape: Landscape, seed: u64) -> Map {
    Map::generate_skirmish(50, 52, landscape, &mut Rng::from_seed(seed), &mut 1).0
}

#[test]
fn natural_features_form_connected_groves_and_ridges_in_each_biome() {
    for landscape in [
        Landscape::Heartland,
        Landscape::Highlands,
        Landscape::Woodlands,
        Landscape::Riverlands,
        Landscape::Archipelago,
    ] {
        let maps = (1..=8)
            .map(|seed| generate(landscape, seed))
            .collect::<Vec<_>>();
        assert_ne!(maps[0], maps[1]);
        assert_eq!(maps[0], generate(landscape, 1));
        for terrain in [Terrain::Hill, Terrain::Forest] {
            let sites = maps.iter().flat_map(|map| {
                map.interior()
                    .filter(|&(x, y)| map.terrain_at(x, y) == terrain)
                    .map(move |(x, y)| {
                        [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)]
                            .into_iter()
                            .any(|(a, b)| map.terrain_at(a, b) == terrain)
                    })
            });
            let (linked, total) = sites.fold((0, 0), |(linked, total), adjacent| {
                (linked + i32::from(adjacent), total + 1)
            });
            assert!(
                linked * 5 > total * 4,
                "{landscape:?} {terrain:?}: {linked}/{total}"
            );
        }
    }
}

#[test]
fn land_maps_keep_their_resource_densities_and_water_boundary() {
    for (landscape, forest, hills) in [
        (Landscape::Heartland, 10, 4),
        (Landscape::Highlands, 8, 18),
        (Landscape::Woodlands, 26, 5),
    ] {
        for seed in [2, 9, 123_456] {
            let map = generate(landscape, seed);
            let count = |t| map.tiles.iter().filter(|&&tile| t == tile).count();
            assert_eq!(count(Terrain::Forest), forest * 24);
            assert_eq!(count(Terrain::Hill), hills * 24);
            assert_eq!(count(Terrain::Water), 200);
        }
    }
}
