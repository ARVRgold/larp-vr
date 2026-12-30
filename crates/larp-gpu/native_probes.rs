/// The first of [`PROBES`] that traces reflections.
const REFLECTIONS: usize = 12;
// Source program, ray sites, DXIL digest of the release package and local SDK build.
// Restrict the offset to known bundled GI programs. Never patch mod shaders.
const PROBES: &[(&str, usize, u128, u128)] = &[
    ("0f9382de73901605", 3, 0x7a28422526512970fa66a6c7d39afa25, 0xaf8fe42bc2fa7d4d99c03482c68779d5),
    ("306e8053bb5c7b83", 5, 0x9147c72c00d45c9061655931fca6e97c, 0x75a3c54e7c9db9787ff713d85a19144d),
    ("3adb6fc86da11a5b", 3, 0x29d66ed24f74c335ca953844de9c0b1f, 0xb4bc5a3350bdb8be7f2e8ab7d9b570b0),
    ("47c46db387f30d7e", 1, 0x06d349c675efaa6d0287edc8029466bd, 0x674a922b566ec73f9b5d8dac55527c6e),
    ("645f920002a6a43f", 1, 0x875baafa54b8746a2988ef6be004bc78, 0xcd85b08b9ab663e4515cdcd7ae667d4f),
    ("9ac4b1d124bf5473", 3, 0x2ad619e7a93c6440adbb7309d43f2636, 0xdeb3177ff3f39a0d36f574a240bd418a),
    ("be1e7049f0bd75d0", 1, 0xdd97f383b72f66a697dc640ce402eb17, 0xcc4fd80d2ca3d36c3a67ef64d8a22442),
    ("c44697c4f620d86e", 1, 0xdd97f383b72f66a697dc640ce402eb17, 0xcc4fd80d2ca3d36c3a67ef64d8a22442),
    ("ca91c1392fd098a4", 5, 0xd9b1ed4b221a0d454fa544748b9f82f7, 0xd8d129e2098ba95f7a86288c913fc661),
    ("d5f6125b52723fc9", 5, 0xd9b1ed4b221a0d454fa544748b9f82f7, 0xd8d129e2098ba95f7a86288c913fc661),
    ("f22a76fcb967ee59", 5, 0xe769f3a4718b20b028a4b36bb972a980, 0xcb2f5bd36bbb560fba9a03eb3f435c43),
    ("f76abe011ea678b3", 3, 0x7a28422526512970fa66a6c7d39afa25, 0xaf8fe42bc2fa7d4d99c03482c68779d5),
    // From here on what mirrors and reflections hit (`REFLECTIONS`).
    ("08e50a381bf0a55d", 3, 0x4ca3fa20f7a3c549441c35303431eb14, 0x4ca3fa20f7a3c549441c35303431eb14),
    ("0fa0a1fcb90a8d21", 3, 0xb8595427122711b460ec2b62fe1d11b1, 0xb8595427122711b460ec2b62fe1d11b1),
    ("381ef16494cc782d", 7, 0x61e060beb0f923f3c4b4c32014b548af, 0x61e060beb0f923f3c4b4c32014b548af),
    ("41d9434155880e8a", 3, 0xfd87cb5587a85dd5f86579203a7890de, 0xfd87cb5587a85dd5f86579203a7890de),
    ("6d7fe7745ab9c6d8", 7, 0xbbb1ea9175f7f6ffba1daf6d6bdbc83f, 0xbbb1ea9175f7f6ffba1daf6d6bdbc83f),
    ("8e5d070d8d4793ea", 7, 0x30b6e186140153509ed289883e502830, 0x30b6e186140153509ed289883e502830),
];

// Native Stereo local-light shadow tracers for the bundled shaders.
// These IDs are independent of the GI allowlist above.
const LOCAL_SHADOWS: &[(&str, u128)] = &[
    ("002e93a6cc2aa355", 0x0b47448cc83a41fdaf7d069f9c9aa16b),
    ("07c93bfb77fecebb", 0xfc9b89faeb3ae0b86cf92cbfc40439af),
    ("0e64f14fae060d04", 0x9d68b42f3b3eb50de260450c5c5752a5),
    ("4e816e1ef600ddcf", 0x0952106e812430a059cded5a1d31a5b3),
    ("559d9f0184e15fe3", 0x21fabb32ea22ad7e829b7ec2e398762d),
    ("96ccb14ef981fd85", 0x2a3fbb02cb928ece1490ee51deebb64f),
    ("dbdbf36298727135", 0xbb81c53c6d8ae1c16fb186504c9648b5),
];

// Directional RT, release 0.9.36. Counts include the contact ray in
// the two leak-plug variants. Only the matching bundled DXIL is eligible.
const SUN_SHADOWS: &[(&str, u128, usize)] = &[
    ("17829ac71aab4e8d", 0x8ae1a3b3db20a6b111e6860cf184e62e, 2),
    ("a1b20bc47e3c9597", 0xc9d1b08391bc1a17fb547de12de59a30, 4),
    ("afeea48bbb9913ad", 0x1b6b8ebf8a61bce472d7451b8ff348db, 3),
    ("e8c962358d862e3f", 0xbacfe7b648926cb74b1cd4507efba089, 5),
];
