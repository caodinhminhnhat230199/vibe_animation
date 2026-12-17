use vbie_draw::{BlendMode, Command, DrawEffect, Encoder, debug_dump, decode};

#[test]
fn effect_layer_wire_contract_and_debug_dump() {
    let mut e = Encoder::new();
    e.effect_begin(0.5, BlendMode::Normal, DrawEffect::Glow, 4.0, 0xff00dfff);
    e.layer_end();
    let expected = [
        0x13, 0, 0, 0, 0x3f, 0, 2, 0, 0, 0x80, 0x40, 0xff, 0xdf, 0, 0xff, 0x0d,
    ];
    assert_eq!(e.as_bytes(), &expected);
    let cmds = decode(&expected).unwrap();
    assert_eq!(
        cmds,
        [
            Command::EffectBegin {
                opacity: 0.5,
                blend: BlendMode::Normal,
                effect: DrawEffect::Glow,
                sigma: 4.0,
                tint: 0xff00dfff
            },
            Command::LayerEnd,
        ]
    );
    assert_eq!(
        debug_dump(&cmds),
        "EFFECT_BEGIN 0.500 normal glow 4.000 #FF00DFFF\nLAYER_END\n"
    );
    let mut bad = expected;
    bad[6] = 0;
    assert!(decode(&bad).is_err());
    assert!(decode(&expected[..14]).is_err());
}
