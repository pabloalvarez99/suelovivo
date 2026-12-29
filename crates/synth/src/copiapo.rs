//! Copiapó, as Sentinel-1 really passed over it from 2023 to 2025.
//!
//! The days come from the Alaska Satellite Facility burst catalogue (searched
//! on 2026-12-28) for the point below. They say when an image exists, not what
//! is in it. Heading and incidence are nominal values for swath IW3, not read
//! from an annotation, and perpendicular baselines are not included.

/// Latitude and longitude of the city centre, degrees.
pub const CENTRE: (f64, f64) = (-27.37, -70.33);
/// Degrees from vertical, nominal for IW3.
pub const INCIDENCE: f64 = 43.0;

/// Ground track azimuth of the descending pass, degrees east of north.
pub const DESCENDING_HEADING: f64 = -167.0;
/// Track 156, burst 156_334172_IW3: days since 2023-01-01.
pub const DESCENDING_DAYS: [u16; 112] = [
    1, 13, 25, 37, 49, 61, 73, 85, 97, 109, 121, 133, 145, 157, 169, 181, 193, 205, 217, 229, 241,
    253, 265, 277, 289, 313, 325, 337, 349, 361, 373, 385, 397, 409, 421, 433, 445, 457, 469, 481,
    493, 505, 517, 529, 541, 553, 565, 577, 589, 601, 613, 625, 637, 649, 673, 685, 697, 709, 721,
    733, 745, 757, 769, 781, 793, 805, 817, 829, 835, 841, 847, 853, 859, 865, 871, 877, 883, 889,
    895, 901, 907, 913, 919, 925, 931, 937, 943, 949, 955, 961, 967, 973, 979, 985, 991, 997, 1003,
    1009, 1015, 1021, 1027, 1033, 1039, 1045, 1051, 1057, 1063, 1069, 1075, 1081, 1087, 1093,
];

/// Ground track azimuth of the ascending pass, degrees east of north.
pub const ASCENDING_HEADING: f64 = -13.0;
/// Track 120, burst 120_257579_IW3: days since 2023-01-01.
pub const ASCENDING_DAYS: [u16; 90] = [
    118, 166, 202, 214, 226, 238, 250, 262, 274, 286, 298, 310, 322, 334, 346, 358, 370, 382, 394,
    406, 418, 430, 442, 454, 466, 478, 490, 502, 514, 526, 550, 562, 574, 586, 598, 610, 622, 634,
    646, 658, 670, 682, 694, 706, 718, 730, 742, 754, 766, 778, 790, 802, 814, 826, 832, 838, 844,
    850, 856, 868, 874, 880, 892, 904, 916, 928, 940, 952, 958, 964, 970, 976, 982, 988, 994, 1000,
    1006, 1012, 1018, 1024, 1030, 1036, 1042, 1048, 1054, 1066, 1072, 1078, 1084, 1090,
];
