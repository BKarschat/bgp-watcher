//! Integrationstests für bgp-watcher-core

#[cfg(test)]
mod tests {
    use bgp_watcher_core::bgp::compute_delta;
    use bgp_watcher_core::models::{Prefix, RpkiStatus};
    use chrono::Utc;
    use ipnetwork::IpNetwork;
    use std::str::FromStr;

    fn make_prefix(cidr: &str, asn: u32) -> Prefix {
        Prefix {
            prefix:      IpNetwork::from_str(cidr).unwrap(),
            origin_as:   asn,
            as_path:     vec![asn],
            observed:    Utc::now(),
            country:     Some("IR".to_string()),
            rpki_status: RpkiStatus::Unknown,
        }
    }

    #[test]
    fn delta_detects_removed_prefix() {
        let baseline = vec![
            make_prefix("5.160.0.0/14", 12880),
            make_prefix("31.14.80.0/20", 44244),
        ];
        let current = vec![
            make_prefix("5.160.0.0/14", 12880),
        ];
        let delta = compute_delta(&baseline, &current, 1);
        assert_eq!(delta.stats.removed_count, 1);
        assert_eq!(delta.stats.added_count, 0);
    }

    #[test]
    fn delta_detects_new_prefix() {
        let baseline = vec![make_prefix("5.160.0.0/14", 12880)];
        let current  = vec![
            make_prefix("5.160.0.0/14",  12880),
            make_prefix("91.108.4.0/22", 62041),
        ];
        let delta = compute_delta(&baseline, &current, 1);
        assert_eq!(delta.stats.added_count, 1);
    }

    #[test]
    fn visibility_pct_drops_on_removal() {
        let baseline = (0..10)
            .map(|i| make_prefix(&format!("10.{}.0.0/24", i), 64500 + i))
            .collect::<Vec<_>>();
        let current = baseline[..5].to_vec();
        let delta = compute_delta(&baseline, &current, 1);
        assert!((delta.stats.visibility_pct - 50.0).abs() < 0.1);
    }
}
