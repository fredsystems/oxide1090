// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Inputs taken from `sdre-rust-adsb-parser`.
//!
//! Provenance: `sdr-enthusiasts/sdre-rust-adsb-parser` (MIT, Copyright (C)
//! 2023-2024 Fred Clausen, the same author as this project), under `src/`.
//! Each frame names the file and test it comes from. They are used as inputs
//! only: the expected values are always the C reference's output, never
//! sdre's, which disagrees with C in places (`tests/es.rs` lists them).
//!
//! The plan counted 16 raw frames; the source holds 17 distinct ones (the
//! two comment-only airborne position frames of `cpr_calculators.rs` make
//! the difference), all included. Every one is a DF11 or DF17 with a valid
//! CRC.

/// A raw hex frame and where it comes from: `(file, test, hex)`.
pub(crate) const RAW_FRAMES: [(&str, &str, &str); 17] = [
    (
        "raw_types/noposition.rs",
        "test_no_position_decoder",
        "8DADC035002D8000000000B16E64",
    ),
    (
        "raw_types/noposition.rs",
        "test_no_position_alternate",
        "8EADC035002D800000000059FDEC",
    ),
    (
        "raw_types/noposition.rs",
        "test_no_position_last",
        "8EADC035002D7000000000B02845",
    ),
    (
        "raw_types/identification.rs",
        "test_identification",
        "8DA69B9C223B5CB5082820C97A87",
    ),
    (
        "raw_types/altitude.rs",
        "altitude",
        "8FA4955D597D8288F8C756559A37",
    ),
    (
        "raw_types/airbornevelocity.rs",
        "airborne velocity",
        "8DC05BCF9909CF0DD00417286F1E",
    ),
    (
        "raw_types/aircraftstatus.rs",
        "aircraft status",
        "8DAB44A7E10289000000008922C1",
    ),
    (
        "raw_types/targetstateandstatusinformation.rs",
        "target state and status",
        "8DABEBE0EA36C866DD5C082732C5",
    ),
    (
        "raw_types/operationstatus.rs",
        "operation status, airborne",
        "8DABBD47F8230006004AB87B5E9E",
    ),
    (
        "raw_types/operationstatus.rs",
        "operation status, surface",
        "8CA231A6F9004402874A38F61073",
    ),
    (
        "helpers/cpr_calculators.rs",
        "decode_from_raw_surface_position",
        "8CAAC4BB401C0175F7E88A134707",
    ),
    (
        "decoders/raw.rs",
        "test_message_by_itself (TC 29)",
        "8DA0CA2DEA57F866C15C088DEF6F",
    ),
    (
        "decoders/raw.rs",
        "test_message_by_itself (TC 31)",
        "8DAE54CAF8050002004AB867A40E",
    ),
    (
        "helpers/encode_adsb_raw_input.rs",
        "raw AVR input (DF11)",
        "5DABE65A2FBFAF",
    ),
    (
        "helpers/encode_adsb_raw_input.rs",
        "raw AVR input (TC 19)",
        "8DA1A3CC9909B814F004127F1107",
    ),
    (
        "helpers/cpr_calculators.rs",
        "comment, even airborne position",
        "8f7c0017581bb01b3e135e818c6f",
    ),
    (
        "helpers/cpr_calculators.rs",
        "comment, odd airborne position",
        "8f7c0017581bb481393da48aef5d",
    ),
];

/// A recorded Beast stream (`helpers/encode_adsb_beast_input.rs`), as hex:
/// `(test, hex)`. Each holds Mode A/C, short, and long frames, escaped `0x1a`
/// bytes, and in places partial frames or extension frames.
pub(crate) const BEAST_STREAMS: [(&str, &str); 5] = [
    (
        "test_adsb_beast_parsing_input",
        concat!(
            "1a310000000000000000001a310000000000000000001a310000000000000000001a310000000000000000001a310000",
            "000000000000001a32003e956861571902e19410faf5481a33003e95688c89128da7c336ea541860015f488a91d71a32",
            "003e9568e7d02a02e19338d4594f1a32003e956909e940020005bccf8d9a1a33003e95697057188dacb18a58bf0394f5",
            "24c77274e51a32003e9569966e205da7ad846c8f0a1a33003e9569bd69188da46f7599153a93b0080679ec701a32003e",
            "9569e411105da5597bee11361a32003e956a237e3d20001718e79e681a32003e956a42940f5da5597bee11371a32003e",
            "956a46c71102e190b8c05c651a32003e956a660130020004bf362cc81a33003e956b06430d8da4fa78ea4c485ced5c08",
            "619f731a33003e956b127ed48da062ef9909f11a1a9004113db8171a33003e956b2a3d168da7d6a899158686b8041371",
            "d2091a32003e956b55753e5da12595361e781a33003e956b808b0d8fa6274ae110980000000094b2491a32003e956bd1",
            "1215020004973e1fe61a33003e956c4ad9108dac154758b980b89b86aeafaa0d1a32003e956d05460e02e19cb08af64f",
            "1a32003e956e0cce435da12595361e781a32003e956e8d2c0f5da5597bee11361a32003e956ea0da3302e19718e0fdc8",
            "1a33003e956ea9aca28da445859909dd1a1af8040ede03021a33003e956eb6aa1d8da7e2da990d8607000416ca83691a",
            "32003e956ecfb820000012005e95741a32003e956ef20f15020004973e1fe61a32003e956f498541020585bc0c18fb1a",
            "33003e956fae75258da178de990d409f10080e8405e81a33003e957005cc558dadd37658ab177cabea6d7a9f5f1a3200",
            "3e95704890115da44187769de41a32003e957082772e02e195310ba26d1a33003e95709f31628da505fee10a04000000",
            "0011ac6c1a33003e9570ae9c5a8dc01e1199105ab7f8041036f7671a33003e957120672b8dad1560990a0d0418040ae4",
            "fc201a33003e9571dd0b0f8dc001ed9915400290041f7dcee91a32003e9571e61c2202e1921921cd851a33003e9571fa",
            "9a3c8da12595e10e040000000086ce8e",
        ),
    ),
    (
        "test_extra_bytes_in_input",
        concat!(
            "1a310000000000000000001a310000000000000000001a310000000000000000001a310000000000000000001a310000",
            "000000000000001a32003e956861571902e19410faf5481a33003e95688c89128da7c336ea541860015f488a91d71a32",
            "003e9568e7d02a02e19338d4594f1a32003e956909e940020005bccf8d9a1a33003e95697057188dacb18a58bf0394f5",
            "24c77274e51a32003e9569966e205da7ad846c8f0a1a33003e9569bd69188da46f7599153a93b0080679ec701a32003e",
            "9569e411105da5597bee11361a32003e956a237e3d20001718e79e681a32003e956a42940f5da5597bee11371a32003e",
            "956a46c71102e190b8c05c651a32003e956a660130020004bf362cc81a33003e956b06430d8da4fa78ea4c485ced5c08",
            "619f731a33003e956b127ed48da062ef9909f11a1a9004113db8171a33003e956b2a3d168da7d6a899158686b8041371",
            "d2091a32003e956b55753e5da12595361e781a33003e956b808b0d8fa6274ae110980000000094b2491a32003e956bd1",
            "1215020004973e1fe61a33003e956c4ad9108dac154758b980b89b86aeafaa0d1a32003e956d05460e02e19cb08af64f",
            "1a32003e956e0cce435da12595361e781a32003e956e8d2c0f5da5597bee11361a32003e956ea0da3302e19718e0fdc8",
            "1a33003e956ea9aca28da445859909dd1a1af8040ede03021a33003e956eb6aa1d8da7e2da990d8607000416ca83691a",
            "32003e956ecfb820000012005e95741a32003e956ef20f15020004973e1fe61a32003e956f498541020585bc0c18fb1a",
            "33003e956fae75258da178de990d409f10080e8405e81a33003e957005cc558dadd37658ab177cabea6d7a9f5f1a3200",
            "3e95704890115da44187769de41a32003e957082772e02e195310ba26d1a33003e95709f31628da505fee10a04000000",
            "0011ac6c1a33003e9570ae9c5a8dc01e1199105ab7f8041036f7671a33003e957120672b8dad1560990a0d0418040ae4",
            "fc201a33003e9571dd0b0f8dc001ed9915400290041f7dcee91a32003e9571e61c2202e1921921cd851a33003e9571fa",
            "9a3c8da12595e10e040000000086ce8e",
        ),
    ),
    (
        "test_extra_bytes_at_end_input",
        concat!(
            "1a310000000000000000001a310000000000000000001a310000000000000000001a310000000000000000001a310000",
            "000000000000001a32003e956861571902e19410faf5481a33003e95688c89128da7c336ea541860015f488a91d71a32",
            "003e9568e7d02a02e19338d4594f1a32003e956909e940020005bccf8d9a1a33003e95697057188dacb18a58bf0394f5",
            "24c77274e51a32003e9569966e205da7ad846c8f0a1a33003e9569bd69188da46f7599153a93b0080679ec701a32003e",
            "9569e411105da5597bee11361a32003e956a237e3d20001718e79e681a32003e956a42940f5da5597bee11371a32003e",
            "956a46c71102e190b8c05c651a32003e956a660130020004bf362cc81a33003e956b06430d8da4fa78ea4c485ced5c08",
            "619f731a33003e956b127ed48da062ef9909f11a1a9004113db8171a33003e956b2a3d168da7d6a899158686b8041371",
            "d2091a32003e956b55753e5da12595361e781a33003e956b808b0d8fa6274ae110980000000094b2491a32003e956bd1",
            "1215020004973e1fe61a33003e956c4ad9108dac154758b980b89b86aeafaa0d1a32003e956d05460e02e19cb08af64f",
            "1a32003e956e0cce435da12595361e781a32003e956e8d2c0f5da5597bee11361a32003e956ea0da3302e19718e0fdc8",
            "1a33003e956ea9aca28da445859909dd1a1af8040ede03021a33003e956eb6aa1d8da7e2da990d8607000416ca83691a",
            "32003e956ecfb820000012005e95741a32003e956ef20f15020004973e1fe61a32003e956f498541020585bc0c18fb1a",
            "33003e956fae75258da178de990d409f10080e8405e81a33003e957005cc558dadd37658ab177cabea6d7a9f5f1a3200",
            "3e95704890115da44187769de41a32003e957082772e02e195310ba26d1a33003e95709f31628da505fee10a04000000",
            "0011ac6c1a33003e9570ae9c5a8dc01e1199105ab7f8041036f7671a33003e957120672b8dad1560990a0d0418040ae4",
            "fc201a33003e9571dd0b0f8dc001ed9915400290041f7dcee91a32003e9571e61c2202e1921921cd851a33003e9571fa",
            "9a3c8da12595e10e040000000086ce8e1a33",
        ),
    ),
    (
        "test_buffer_left_over_reassembly (both chunks, concatenated)",
        concat!(
            "1a33019b5268f7ae2f8da61f0e99153119b004132ce9fc1a32019b52691a1ae3b3020003a0e3602b1a33019b52699de5",
            "648da13501990d5c1610041b6dd9cc1a33019b5269bbb6178da1314e9909f10090042242c97b1a32019b526a79f41b02",
            "000480c2604c1a32019b526a8a980f02e1963f7c91f31a32019b526aef1c1602e1991144c4231a32019b526b13391002",
            "e197b0ecbc4b1a32019b526b6e5e0b02e1963d19ad631a32019b526b9e681e02e197b0e3a3e31a32019b526bd6ce1902",
            "e197b0e198e81a32019b526c10c31d02e19910baa7911a33019b526c6c2d228da4acf39911be0778081f64ae691a3301",
            "9b526ccbd8118da63f5259a5b3a2c725b743b83f1a32019b526d743aca5dade8ae529bd51a33019b526de0608c8da77c",
            "26e10f9900000000b1a1301a33019b526e6c1c228da4acf359d30453de09e025400a1a32019b526f02c55820001690e3",
            "618e1a33019b526f1482608dab8112ea0fb8c4e13c08035dc71a32019b526f64bb8c20001a1a32aa880a1a32019b526f",
            "75791502e19a30a35a1c1a33019b526f89e2728da426a5990d4da250041f7c3c371a33019b526fb6963d8da3c9c558bf",
            "07c838566bacc935",
        ),
    ),
    (
        "test_double_ends_in_message_and_end_of_frame",
        concat!(
            "1a3301b5bf520c771d8dab9740592f1698b5946ede108e1a3301b5bf5216161b8dab974099147903500409957a181a32",
            "01b5bf539f896d5da44cfd32041a1a1a3301b5bf53d08a4c8da203a99911be92f0081dd5dbb81a3301b5bf543dab338d",
            "ae5d099910058c481011a4ccde1a3301b5bf545ace278dac3e3a234d7075c37820c0ebc11a3301b5bf547ee42f8daa9b",
            "429911ea0430042291f4e41a3201b5bf550eb14002e197b11488081a3201b5bf55fdcbb35da445cd4d44f51a3201b5bf",
            "5611622002e617183d3dc71a3301b5bf566691118da091fd58af93c130ebd40ad7931a3201b5bf56db092102e617183d",
            "3dc71a3201b5bf57354d6b5da44cfd32041a1a1a3201b5bf575a182e5da33eda5337521a3301b5bf575cff128dabe056",
            "58bf0734f1980dc9ee541a3201b5bf5768e5245dacf0dacd61ab1a3201b5bf57a7fa2002e617183d3dc71a3201b5bf58",
            "25641102e615b9d152461a3301b5bf583233248dabd94d58c390c8c42866eeb7bc1a3201b5bf59ec5d6d5da44cfd3204",
            "1a1a1a3201b5bf5a11282d5da33eda5337521a3201b5bf5a1ff4235dacf0dacd61ab1a3201b5bf5af0cd115da0f9e714",
            "6e1e1a3201b5bf5be7bc6c5da44cfd32041a1a",
        ),
    ),
];
