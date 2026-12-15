//! 拉康三界与初级过程两件纯规则的验收用例。
//!
//! ②的证明口径（规格 §3 的口径逐字）：`condense` / `displace` 的**签名里没有端口泛型参**
//! ——本文件以显式函数指针类型把这一事实写进编译面（签名一旦接受端口就无法强转成功），
//! 并且整份用例**不构造任何 Fake LLM**；同时核对 `lacan.primary_image` 位点的归属：它归
//! 叙事模拟侧自持（L1 的六片分区表），核心侧任务表不承载它，且六片互不相交、并集恰为
//! `Model::ALL`（漏归类一位即被这条断言抓住）。全片无网络面。

use std::collections::BTreeSet;

use kernel_schema::Model;
use kernel_schema::consts::{
    OWNED_BY_AGENT, OWNED_BY_CORE, OWNED_BY_NONE, OWNED_BY_NOVEL, OWNED_BY_SIM, OWNED_BY_WORLD_MECH,
};
use narrative_core::tasks::overrides::TASK_TABLE;
use narrative_sim::lacan::{Orders, build_three_orders, condense, displace, trauma_kernel};
use support::assert_matches;

/// 混合记法的固定输入：三界各至少三条，另有空白条目与重名条目。
fn mixed() -> Vec<String> {
    vec![
        String::from("甲-信任->乙"),
        String::from("乙-畏惧->甲"),
        String::from("位势[服从丙;支配丁]"),
        String::from("甲-依赖->乙(存疑)"),
        String::from("移情:乙影射早年的母亲"),
        String::from("甲在祠堂里摔了碗"),
        String::from("夜里总梦见一扇没关的门"),
        String::from("甲在祠堂里摔了碗"),
        String::from("   "),
    ]
}

/// ① 三界分捡同输入两次逐项相等（`Orders` 的 `PartialEq` 逐字段比较）。
#[test]
fn three_orders_are_stable_across_two_runs() {
    let input = mixed();
    let first = build_three_orders(&input);
    let second = build_three_orders(&input);
    assert_eq!(first, second);

    // 三界各自的条目也逐项相等（不只比长度）。
    for (left, right) in first
        .symbolic
        .iter()
        .zip(second.symbolic.iter())
        .chain(first.imaginary.iter().zip(second.imaginary.iter()))
        .chain(first.real.iter().zip(second.real.iter()))
    {
        assert_eq!(left, right);
    }
}

/// ① 三界按记法分捡：关系 ⇒ 象征界，标注 ⇒ 想象界，其余 ⇒ 实在界；空白条目不入界。
#[test]
fn three_orders_bucket_by_notation() {
    let orders = build_three_orders(&mixed());
    assert_eq!(
        orders.symbolic,
        vec![
            String::from("甲-信任->乙"),
            String::from("乙-畏惧->甲"),
            String::from("位势[服从丙;支配丁]"),
        ]
    );
    assert_eq!(
        orders.imaginary,
        vec![
            String::from("甲-依赖->乙(存疑)"),
            String::from("移情:乙影射早年的母亲"),
        ]
    );
    // 重名条目在实在界保留两条（分捡不是去重口），空白条目被跳过。
    assert_eq!(
        orders.real,
        vec![
            String::from("甲在祠堂里摔了碗"),
            String::from("夜里总梦见一扇没关的门"),
            String::from("甲在祠堂里摔了碗"),
        ]
    );
    assert_eq!(
        orders
            .symbolic
            .len()
            .saturating_add(orders.imaginary.len())
            .saturating_add(orders.real.len()),
        8
    );
}

/// ① 创伤核同输入两次逐项相等，且等于实在界的保序去重。
#[test]
fn trauma_kernel_is_stable_and_dedups_real() {
    let orders = build_three_orders(&mixed());
    let first = trauma_kernel(&orders);
    let second = trauma_kernel(&orders);
    assert_eq!(first, second);
    assert_eq!(
        first,
        vec![
            String::from("甲在祠堂里摔了碗"),
            String::from("夜里总梦见一扇没关的门"),
        ]
    );
}

/// ① 创伤核的回退链：实在界空 ⇒ 想象界首条；两界皆空 ⇒ 空表（不 panic）。
#[test]
fn trauma_kernel_falls_back_to_imaginary_then_empty() {
    let annotated = build_three_orders(&[String::from("甲-依赖->乙(存疑)")]);
    assert!(annotated.real.is_empty());
    assert_eq!(
        trauma_kernel(&annotated),
        vec![String::from("甲-依赖->乙(存疑)")]
    );

    let empty = Orders::default();
    assert!(trauma_kernel(&empty).is_empty());
}

/// ② 纯规则两件：签名里没有端口泛型参（类型标注即编译期证明），且不构造任何 LLM。
#[test]
fn pure_rules_have_no_port_in_their_signatures() {
    // 若签名新增端口泛型参（`&P` / `Port`），这两处强转即编译失败。
    let condense_fn: fn(&[String]) -> String = condense;
    let displace_fn: fn(&str, &str) -> String = displace;

    let materials = vec![
        String::from("祠堂里的香灰落了满地"),
        String::from("祠堂里的香灰落了满地"),
        String::from("雨点砸在瓦上"),
        String::from("短"),
    ];
    let condensed = condense_fn(&materials);
    assert_eq!(
        condensed,
        String::from("祠堂里的香灰落了满地、雨点砸在瓦上")
    );

    let shifted = displace_fn("父亲在祠堂里摔了碗", "那场雨");
    assert_eq!(shifted, String::from("那场雨在祠堂里摔了碗"));
}

/// ② 凝缩的确定性与宽度截断：同输入两次同串；去重键同宽（前 6 字符）。
#[test]
fn condense_is_deterministic_and_keyed_by_prefix() {
    let materials = vec![
        String::from("林照在祠堂痛哭失声"),
        String::from("林照在祠堂痛哭失声"),
        String::from("林照在祠堂外发呆"),
    ];
    let first = condense(&materials);
    let second = condense(&materials);
    assert_eq!(first, second);
    // 前两条同键（前 6 字符相同）⇒ 只留首条；第三条第 6 字不同 ⇒ 另起一段。
    assert_eq!(first, String::from("林照在祠堂痛哭失声、林照在祠堂外发呆"));
    // 空素材表 ⇒ 空串（不 panic、不返回占位符）。
    assert!(condense(&[]).is_empty());
}

/// ② 移置的确定性、空入参、句首非直指段与截断上限。
#[test]
fn displace_is_deterministic_and_bounded() {
    let first = displace("乙在雨夜把我赶出门外，我一个人走了很久", "那个背影");
    let second = displace("乙在雨夜把我赶出门外，我一个人走了很久", "那个背影");
    assert_eq!(first, second);
    assert_eq!(
        first,
        String::from("那个背影在雨夜把我赶出门外，我一个人走了很久")
    );

    // 空 `onto` ⇒ 原样保留（trim 后）。
    assert_eq!(
        displace("  甲把门关上了  ", ""),
        String::from("甲把门关上了")
    );
    // 空 `item` ⇒ 空串。
    assert!(displace("   ", "那个背影").is_empty());
    // 句首即虚词（没有直指段）⇒ 不替换，避免把谓述段整段吞掉。
    assert_eq!(
        displace("在雨里站了很久", "那个背影"),
        String::from("在雨里站了很久")
    );

    // 截断上限 60 字符：载体过长时按字符截断（不按字节，不断开多字节字符）。
    let long_onto = "那".repeat(70);
    let shifted = displace("父亲在祠堂里", &long_onto);
    assert_eq!(shifted.chars().count(), 60);
}

/// ② 位点登记完整：`lacan.primary_image` 归叙事模拟侧自持（L1 的六片分区表），核心侧任务表
/// 不承载它；六片互不相交、并集恰为 `Model::ALL`（一位点一套的全局载体：漏归类一位即被这条
/// 断言抓住）。
#[test]
fn primary_image_site_is_registered() {
    assert_eq!(Model::LacanPrimaryImage.as_str(), "lacan.primary_image");
    // 位点由 `kernel_schema` 的闭集承载（本 crate 不自建 `Model`）：落盘串往返回到同一位点。
    assert_matches!(
        Model::try_from("lacan.primary_image"),
        Ok(Model::LacanPrimaryImage)
    );

    // 归属：**无生产调用方**（`OWNED_BY_NONE`）。本 crate 的 `lacan` 是零 LLM 的纯规则模块
    // （模块头自述四件纯规则），全仓没有任何提示词或回包契约用这个位点 ⇒ 不归任何持有片。
    // 将来真接 LLM 时再归类。
    assert!(OWNED_BY_NONE.contains(&Model::LacanPrimaryImage));
    assert!(!OWNED_BY_SIM.contains(&Model::LacanPrimaryImage));
    assert!(!OWNED_BY_CORE.contains(&Model::LacanPrimaryImage));
    // 核心侧任务表只承载核心侧位点 ⇒ 不承载本侧位点（一份契约只住一处）。
    let task: Option<&narrative_core::tasks::overrides::Handler> =
        TASK_TABLE.get(&Model::LacanPrimaryImage);
    assert!(task.is_none(), "核心侧任务表不得承载叙事模拟侧自持的位点");

    // 六片分区：互不相交、并集恰为 `Model::ALL`（新增 `Model` 变体必须同时归类）。
    let slices: [&[Model]; 6] = [
        OWNED_BY_CORE,
        OWNED_BY_AGENT,
        OWNED_BY_SIM,
        OWNED_BY_NOVEL,
        OWNED_BY_WORLD_MECH,
        OWNED_BY_NONE,
    ];
    let mut seen: BTreeSet<Model> = BTreeSet::new();
    for slice in slices {
        for kind in slice {
            assert!(seen.insert(*kind), "位点 {kind:?} 被两片同时归类");
        }
    }
    assert_eq!(
        seen.len(),
        Model::ALL.len(),
        "六片并集与 `Model::ALL` 不等长"
    );
    for kind in Model::ALL {
        assert!(seen.contains(kind), "位点 {kind:?} 未归类");
    }
}
