//! The millimetre-to-raw actuation tables of SteelSeries GG.
//!
//! GG shows the actuation point of a key in millimetres and keeps the raw
//! values the key is released at and fires at. The scale is not linear and it
//! differs from family to family, so GG ships one table per family. These are
//! those tables, read out of the bundle of the installed SteelSeries GG on
//! 2026-10-29; the family of every table is named in `docs/reconstructed/database.md`.
//!
//! The tables are the values GG writes, not a calibration of the hardware: a
//! key whose stored raw values are not one of the steps of its table has no
//! distance to show, and the editor falls back to the raw values.

use crate::devices::product_ids;

/// One step of an actuation table.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Step {
    /// The distance in tenths of a millimetre.
    pub tenths_mm: u16,
    /// The raw value the key is released at.
    pub reset: u8,
    /// The raw value the key fires at.
    pub actuation: u8,
}

/// The table of the Apex Pro (2018) and of the Apex Pro TKL (2018).
///
/// GG names this family `apex_pro`; the bundle calls the table `Wp`.
const APEX_PRO: &str = "\
0.1:6:6 0.2:5:6 0.3:6:8 0.4:8:10 0.5:10:11 0.6:11:13 0.7:13:15 0.8:15:18 0.9:18:20 1:20:23 \
1.1:23:25 1.2:25:28 1.3:28:31 1.4:31:35 1.5:35:38 1.6:38:42 1.7:42:46 1.8:46:50 1.9:50:55 \
2:55:59 2.1:59:64 2.2:64:70 2.3:70:76 2.4:76:82 2.5:82:89 2.6:89:96 2.7:96:104 2.8:104:113 \
2.9:113:123 3:123:133 3.1:133:144 3.2:144:156 3.3:156:170 3.4:170:184 3.5:184:192 \
3.6:192:200 3.7:200:208 3.8:208:217 3.9:210:217 4:212:217";

/// The table of the Apex Pro (2024).
///
/// GG names this family `apex_pro_2024`.
const APEX_PRO_2024: &str = "\
0.1:5:5 0.2:4:5 0.3:5:6 0.4:6:8 0.5:8:10 0.6:10:12 0.7:12:14 0.8:14:16 0.9:16:18 1:18:21 \
1.1:20:23 1.2:23:26 1.3:25:28 1.4:28:31 1.5:31:34 1.6:34:38 1.7:38:42 1.8:42:46 1.9:46:50 \
2:50:55 2.1:55:60 2.2:60:65 2.3:65:71 2.4:71:77 2.5:77:84 2.6:84:91 2.7:91:99 2.8:99:108 \
2.9:108:118 3:118:128 3.1:128:134 3.2:139:151 3.3:152:165 3.4:165:180 3.5:184:188 \
3.6:192:197 3.7:201:206 3.8:197:215 3.9:199:215 4:201:215";

/// The table of the Apex Pro Mini.
///
/// GG names this family `apex_pro_mini`.
const APEX_PRO_MINI: &str = "\
0.1:6:6 0.2:5:6 0.3:6:7 0.4:7:9 0.5:9:11 0.6:11:13 0.7:13:15 0.8:15:18 0.9:18:20 1:20:23 \
1.1:23:25 1.2:25:28 1.3:28:31 1.4:31:35 1.5:35:38 1.6:38:42 1.7:42:46 1.8:46:50 1.9:50:54 \
2:54:59 2.1:59:64 2.2:64:70 2.3:70:76 2.4:76:83 2.5:83:90 2.6:90:97 2.7:97:105 2.8:105:114 \
2.9:114:123 3:123:133 3.1:133:145 3.2:145:157 3.3:157:171 3.4:171:185 3.5:185:193 \
3.6:193:201 3.7:201:209 3.8:209:218 3.9:211:218 4:213:218";

/// The table of the Apex Pro Mini (2024).
///
/// GG names this family `apex_pro_mini_2024`.
const APEX_PRO_MINI_2024: &str = "\
0.1:5:5 0.2:4:5 0.3:5:6 0.4:6:8 0.5:8:10 0.6:10:12 0.7:12:14 0.8:14:16 0.9:16:18 1:18:20 \
1.1:20:23 1.2:23:26 1.3:26:28 1.4:28:31 1.5:31:34 1.6:34:38 1.7:38:42 1.8:42:46 1.9:46:50 \
2:50:55 2.1:55:60 2.2:60:65 2.3:65:71 2.4:71:78 2.5:78:85 2.6:85:92 2.7:92:100 2.8:100:108 \
2.9:108:118 3:118:128 3.1:128:140 3.2:140:153 3.3:153:167 3.4:167:182 3.5:182:187 \
3.6:187:193 3.7:193:199 3.8:199:205 3.9:205:211 4:211:217";

/// The table of the Apex Pro Mini Wireless.
///
/// GG names this family `apex_pro_mini_wireless`.
const APEX_PRO_MINI_WIRELESS: &str = "\
0.1:6:6 0.2:5:6 0.3:6:7 0.4:7:9 0.5:9:11 0.6:11:13 0.7:13:15 0.8:15:18 0.9:18:20 1:20:23 \
1.1:23:25 1.2:25:28 1.3:28:31 1.4:31:35 1.5:34:38 1.6:38:42 1.7:42:46 1.8:46:50 1.9:50:54 \
2:54:59 2.1:59:64 2.2:64:70 2.3:70:76 2.4:76:82 2.5:82:89 2.6:89:96 2.7:96:104 2.8:104:113 \
2.9:113:123 3:123:133 3.1:133:145 3.2:145:157 3.3:157:171 3.4:171:184 3.5:184:192 \
3.6:192:200 3.7:200:208 3.8:208:217 3.9:210:217 4:212:217";

/// The table of the Apex Pro TKL (2022) and of the Apex Pro TKL Wireless.
///
/// GG names these families `apex_pro_tkl_2022` and `apex_pro_tkl_wireless`.
const APEX_PRO_TKL_2022: &str = "\
0.1:5:5 0.2:4:5 0.3:5:6 0.4:6:8 0.5:8:10 0.6:10:12 0.7:12:14 0.8:14:16 0.9:16:18 1:18:21 \
1.1:21:24 1.2:24:27 1.3:27:30 1.4:29:33 1.5:33:36 1.6:36:39 1.7:40:43 1.8:42:47 1.9:47:52 \
2:52:57 2.1:57:62 2.2:62:68 2.3:68:74 2.4:74:81 2.5:81:88 2.6:87:95 2.7:95:104 2.8:104:114 \
2.9:114:124 3:123:134 3.1:134:147 3.2:147:161 3.3:161:175 3.4:174:189 3.5:189:197 \
3.6:197:206 3.7:206:215 3.8:215:224 3.9:217:224 4:219:224";

/// The table of the Apex Pro TKL (2024).
///
/// GG names this family `apex_pro_tkl_2024`.
const APEX_PRO_TKL_2024: &str = "\
0.1:4:4 0.2:3:4 0.3:4:5 0.4:5:7 0.5:7:8 0.6:8:10 0.7:10:11 0.8:11:13 0.9:13:15 1:15:17 \
1.1:17:19 1.2:19:22 1.3:22:24 1.4:24:27 1.5:27:30 1.6:30:34 1.7:34:37 1.8:37:40 1.9:40:44 \
2:44:49 2.1:49:54 2.2:54:59 2.3:59:65 2.4:65:72 2.5:72:79 2.6:79:86 2.7:86:94 2.8:94:103 \
2.9:103:113 3:113:124 3.1:124:136 3.2:136:148 3.3:148:164 3.4:164:180 3.5:180:189 \
3.6:189:199 3.7:199:209 3.8:209:219 3.9:211:219 4:213:219";

/// The table of the Apex Pro TKL Wireless (2024).
///
/// GG names this family `apex_pro_tkl_wireless_2024`. It has no step at
/// 1.1 mm, so the table holds 39 steps and not 40.
const APEX_PRO_TKL_WIRELESS_2024: &str = "\
0.1:4:4 0.2:3:4 0.3:4:5 0.4:5:7 0.5:7:8 0.6:8:10 0.7:10:12 0.8:12:14 0.9:14:16 1:16:18 \
1.2:20:22 1.3:22:25 1.4:25:28 1.5:28:31 1.6:31:34 1.7:34:38 1.8:38:41 1.9:41:45 2:45:49 \
2.1:49:54 2.2:54:59 2.3:59:65 2.4:65:71 2.5:71:78 2.6:78:85 2.7:85:93 2.8:93:102 2.9:102:112 \
3:112:122 3.1:122:134 3.2:134:147 3.3:147:162 3.4:162:177 3.5:177:186 3.6:186:196 \
3.7:196:206 3.8:206:216 3.9:208:216 4:210:216";

/// The actuation table of a keyboard family.
#[derive(Clone, Debug)]
pub struct Table {
    steps: Vec<Step>,
}

impl Table {
    /// The table of a keyboard, by its USB product ID.
    ///
    /// `None` for the keyboards GG gives no millimetre scale: the Apex 9 has
    /// no adjustable actuation point, and the older keyboards have none.
    pub fn for_product(product_id: u16) -> Option<Self> {
        let text = match product_id {
            product_ids::APEX_PRO | product_ids::APEX_PRO_TKL => APEX_PRO,
            product_ids::APEX_PRO_2024 => APEX_PRO_2024,
            product_ids::APEX_PRO_MINI => APEX_PRO_MINI,
            product_ids::APEX_PRO_MINI_2024 => APEX_PRO_MINI_2024,
            product_ids::APEX_PRO_MINI_WIRELESS => APEX_PRO_MINI_WIRELESS,
            product_ids::APEX_PRO_TKL_2023 | product_ids::APEX_PRO_TKL_2023_WIRELESS => APEX_PRO_TKL_2022,
            product_ids::APEX_PRO_TKL_2024 => APEX_PRO_TKL_2024,
            product_ids::APEX_PRO_TKL_WIRELESS_2024 => APEX_PRO_TKL_WIRELESS_2024,
            _ => return None,
        };
        // The tables are written out of GG's own bundle, so they hold no bad
        // entry; the test below reads every one of them.
        Self::parse(text).ok()
    }

    /// Read a table.
    fn parse(text: &str) -> Result<Self, String> {
        let mut steps = Vec::new();
        for entry in text.split_whitespace() {
            let mut parts = entry.split(':');
            let (Some(distance), Some(reset), Some(actuation), None) =
                (parts.next(), parts.next(), parts.next(), parts.next())
            else {
                return Err(format!("the entry {entry} is not a distance and two raw values"));
            };
            steps.push(Step {
                tenths_mm: tenths_of(distance)?,
                reset: raw_of(reset, entry)?,
                actuation: raw_of(actuation, entry)?,
            });
        }
        Ok(Self { steps })
    }

    /// Every step of the table, from the shallowest to the deepest.
    pub fn steps(&self) -> &[Step] {
        &self.steps
    }

    /// The step at a distance, in tenths of a millimetre.
    pub fn step_at(&self, tenths_mm: u16) -> Option<&Step> {
        self.steps.iter().find(|step| step.tenths_mm == tenths_mm)
    }

    /// The step that holds the raw values.
    pub fn step_for(&self, reset: u8, actuation: u8) -> Option<&Step> {
        self.steps
            .iter()
            .find(|step| step.reset == reset && step.actuation == actuation)
    }
}

/// The tenths of a millimetre a distance of GG's table names.
///
/// GG writes the distances the way it writes them in its own tables: `.1` for
/// a tenth of a millimetre, `1` for a whole one and `1.1` for a tenth more.
fn tenths_of(distance: &str) -> Result<u16, String> {
    let (whole, fraction) = distance.split_once('.').unwrap_or((distance, ""));
    if fraction.len() > 1 {
        return Err(format!("the distance {distance} is finer than a tenth of a millimetre"));
    }
    let whole = if whole.is_empty() {
        0
    } else {
        whole
            .parse::<u16>()
            .map_err(|_| format!("the distance {distance} is not a distance"))?
    };
    let fraction = if fraction.is_empty() {
        0
    } else {
        fraction
            .parse::<u16>()
            .map_err(|_| format!("the distance {distance} is not a distance"))?
    };
    Ok(whole * 10 + fraction)
}

/// A raw value of a table.
fn raw_of(value: &str, entry: &str) -> Result<u8, String> {
    value
        .parse::<u8>()
        .map_err(|_| format!("the entry {entry} holds a raw value that is not a byte"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tables_of_the_products_are_read() {
        for product_id in [
            product_ids::APEX_PRO,
            product_ids::APEX_PRO_TKL,
            product_ids::APEX_PRO_2024,
            product_ids::APEX_PRO_MINI,
            product_ids::APEX_PRO_MINI_2024,
            product_ids::APEX_PRO_MINI_WIRELESS,
            product_ids::APEX_PRO_TKL_2023,
            product_ids::APEX_PRO_TKL_2023_WIRELESS,
            product_ids::APEX_PRO_TKL_2024,
            product_ids::APEX_PRO_TKL_WIRELESS_2024,
        ] {
            let table = Table::for_product(product_id).expect("the table of the product");
            assert!(
                table.steps().len() >= 39,
                "the table of 0x{product_id:04x} holds {} steps",
                table.steps().len()
            );
        }
    }

    #[test]
    fn every_table_holds_the_point_gg_defaults_to() {
        // GG's default is 1.8 mm for every family but the Apex Pro Mini (2024),
        // whose default is 1.9 mm.
        let cases = [
            (product_ids::APEX_PRO, 18, 46, 50),
            (product_ids::APEX_PRO_TKL, 18, 46, 50),
            (product_ids::APEX_PRO_2024, 18, 42, 46),
            (product_ids::APEX_PRO_MINI, 18, 46, 50),
            (product_ids::APEX_PRO_MINI_2024, 19, 46, 50),
            (product_ids::APEX_PRO_MINI_WIRELESS, 18, 46, 50),
            (product_ids::APEX_PRO_TKL_2023, 18, 42, 47),
            (product_ids::APEX_PRO_TKL_2023_WIRELESS, 18, 42, 47),
            (product_ids::APEX_PRO_TKL_2024, 18, 37, 40),
            (product_ids::APEX_PRO_TKL_WIRELESS_2024, 18, 38, 41),
        ];
        for (product_id, tenths_mm, reset, actuation) in cases {
            let table = Table::for_product(product_id).expect("the table of the product");
            let step = table.step_at(tenths_mm).expect("the default point of the family");
            assert_eq!(
                (step.reset, step.actuation),
                (reset, actuation),
                "the default point of 0x{product_id:04x} is wrong"
            );
        }
    }

    #[test]
    fn a_keyboard_without_a_scale_has_no_table() {
        // The Apex 9 has no adjustable actuation point in GG.
        assert!(Table::for_product(product_ids::APEX_9_MINI).is_none());
        assert!(Table::for_product(product_ids::APEX_9_TKL).is_none());
        assert!(Table::for_product(0xFFFF).is_none());
    }

    #[test]
    fn the_table_of_the_2022_platform_holds_the_values_gg_writes() {
        let table = Table::for_product(product_ids::APEX_PRO_TKL_2023).expect("the table");
        // GG's default for the family is 1.8 mm.
        let step = table.step_at(18).expect("the 1.8 mm step");
        assert_eq!(step.reset, 42);
        assert_eq!(step.actuation, 47);
        // The 1.0 mm step of the family is the one the profile writer knows.
        let step = table.step_at(10).expect("the 1.0 mm step");
        assert_eq!(step.reset, 18);
        assert_eq!(step.actuation, 21);
    }

    #[test]
    fn a_raw_value_finds_its_distance() {
        let table = Table::for_product(product_ids::APEX_PRO_TKL_2023).expect("the table");
        let step = table.step_for(42, 47).expect("the step of the raw values");
        assert_eq!(step.tenths_mm, 18);
        // A raw value the table does not hold has no distance.
        assert!(table.step_for(1, 2).is_none());
    }

    #[test]
    fn the_distance_of_a_step_is_read_as_gg_writes_it() {
        assert_eq!(tenths_of("1").expect("the distance"), 10);
        assert_eq!(tenths_of("1.1").expect("the distance"), 11);
        assert_eq!(tenths_of("4").expect("the distance"), 40);
        assert!(tenths_of("1.01").is_err());
    }

    /// The Apex Pro 2024 table read from GG's bundle is what GG sent the keyboard, step by step
    /// (captures of 2026-12-07), and what the canary admits.
    #[test]
    fn apex_pro_2024_table_is_what_gg_sends() {
        let table = Table::for_product(product_ids::APEX_PRO_2024).expect("the table");
        let sent: Vec<(u8, u8)> = table.steps().iter().map(|step| (step.actuation, step.reset)).collect();
        assert_eq!(
            sent,
            crate::devices::keyboards::apex_pro::gen3::editor::GG_ACTUATION_STEPS
        );
        let tenths: Vec<u16> = table.steps().iter().map(|step| step.tenths_mm).collect();
        assert_eq!(tenths, (1..=40).collect::<Vec<_>>());
    }
}
