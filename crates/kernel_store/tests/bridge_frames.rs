//! 双原子帧协议用例：同目录闸、原子写字节序、无帧 / 坏帧两态、读后焚毁。

#![expect(clippy::unwrap_used, reason = "测试")]

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use kernel_schema::port::{Ctx, Kind, Loud, Sink};
use kernel_schema::value::canonical_json;
use serde_json::{Value, json};
use support::assert_matches;

use kernel_store::Error;
use kernel_store::bridge::Bridge;

/// 假 Sink：只记降级事件（kind + note）。
#[derive(Default)]
struct Dummy {
    events: Vec<(Kind, String)>,
}

impl Sink for Dummy {
    fn degrade(&mut self, kind: Kind, _ctx: Ctx<'_>, note: &str) {
        self.events.push((kind, note.to_string()));
    }

    fn drop_item(&mut self, kind: Kind, _ctx: Ctx<'_>, note: &str) {
        self.events.push((kind, note.to_string()));
    }

    fn tick(&mut self, kind: Kind, _n: u64) {
        self.events.push((kind, String::new()));
    }

    fn fail(&mut self, kind: Kind, _ctx: Ctx<'_>, note: &str) -> Loud {
        Loud {
            kind,
            note: note.to_string(),
        }
    }
}

/// 当前工作目录下的唯一临时子目录（路径闸只收根下相对片段，故用相对目录）。
fn frame_dir(tag: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let rel = PathBuf::from(format!(
        ".bridge-frames-{tag}-{}-{stamp}",
        std::process::id()
    ));
    fs::create_dir_all(&rel).unwrap();
    rel
}

/// 同一帧目录内的两帧路径。
fn frame_paths(dir: &Path) -> (PathBuf, PathBuf) {
    (dir.join("state.json"), dir.join("input.json"))
}

#[test]
fn 两帧不同目录被拒() {
    let dir_a = frame_dir("dir-a");
    let dir_b = frame_dir("dir-b");
    let (state_a, _input_a) = frame_paths(&dir_a);
    let (_state_b, input_b) = frame_paths(&dir_b);

    let err = Bridge::new(&state_a, &input_b).unwrap_err();
    assert_matches!(err, Error::Fs(_));

    fs::remove_dir_all(&dir_a).unwrap();
    fs::remove_dir_all(&dir_b).unwrap();
}

#[test]
fn 写侧原子写后目标文件字节与_canonical_json_一致() {
    let dir = frame_dir("write");
    let (state, input) = frame_paths(&dir);
    let mut bridge = Bridge::new(&state, &input).unwrap();
    let payload = json!({"turn": 3, "scene": "桥", "agents": []});
    let mut sink = Dummy::default();

    bridge.write_state(&payload, &mut sink).unwrap();

    let text = fs::read_to_string(&state).unwrap();
    assert_eq!(text, canonical_json(&payload).unwrap());
    assert!(state.exists(), "state 帧应已落盘");
    assert!(!input.exists(), "input 帧不该被写侧创建");

    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn 校验不过不写半帧() {
    let dir = frame_dir("reject");
    let (state, input) = frame_paths(&dir);
    let mut bridge = Bridge::new(&state, &input).unwrap();
    let mut sink = Dummy::default();

    // 值域闸拒收的浮点（`0 < |x| < 1e-4`）：canonical 化失败 ⇒ 零落盘。
    let bad: Value = json!({"x": 0.00001});
    let err = bridge.write_state(&bad, &mut sink).unwrap_err();
    assert_matches!(err, Error::Schema(_));
    assert!(!state.exists(), "校验不过不得留下半帧");

    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn 无帧读回_none() {
    let dir = frame_dir("empty");
    let (state, input) = frame_paths(&dir);
    let mut bridge = Bridge::new(&state, &input).unwrap();
    let mut sink = Dummy::default();

    assert!(bridge.read_state(&mut sink).unwrap().is_none());
    assert!(bridge.read_input(false, &mut sink).unwrap().is_none());

    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn 注入坏帧出错且降级账恰一条_bridge_bad_frame() {
    let dir = frame_dir("corrupt");
    let (state, input) = frame_paths(&dir);
    let mut bridge = Bridge::new(&state, &input).unwrap();

    // 坏帧一：字节是合法 UTF-8 但不是合法 JSON。
    fs::write(&state, "{不是 json".as_bytes()).unwrap();
    let mut sink = Dummy::default();
    let err = bridge.read_state(&mut sink).unwrap_err();
    assert_matches!(err, Error::FrameCorrupt { side: "state", .. });
    assert_eq!(sink.events.len(), 1, "降级账须恰一条：{:?}", sink.events);
    assert_eq!(sink.events[0].0, Kind::StoreCorruptRow);
    assert_eq!(sink.events[0].1, "bridge.bad_frame");

    // 坏帧二：字节不是合法 UTF-8（严格解码失败即坏帧，不做有损解码）。
    fs::write(&state, [0xff, 0xfe, b'{']).unwrap();
    let mut sink = Dummy::default();
    let err = bridge.read_state(&mut sink).unwrap_err();
    assert_matches!(err, Error::FrameCorrupt { side: "state", .. });
    assert_eq!(sink.events.len(), 1, "降级账须恰一条：{:?}", sink.events);
    assert_eq!(sink.events[0].1, "bridge.bad_frame");

    // input 侧同形：坏帧 ⇒ `side = "input"`，降级账同串。
    fs::write(&input, b"not-json").unwrap();
    let mut sink = Dummy::default();
    let err = bridge.read_input(false, &mut sink).unwrap_err();
    assert_matches!(err, Error::FrameCorrupt { side: "input", .. });
    assert_eq!(sink.events.len(), 1, "降级账须恰一条：{:?}", sink.events);
    assert_eq!(sink.events[0].0, Kind::StoreCorruptRow);
    assert_eq!(sink.events[0].1, "bridge.bad_frame");

    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn 读后焚毁后回_none() {
    let dir = frame_dir("burn");
    let (state, input) = frame_paths(&dir);
    let mut bridge = Bridge::new(&state, &input).unwrap();
    let mut sink = Dummy::default();

    let payload = json!({"seq": 1, "verb": "note", "value": 3});
    bridge.write_input(&payload, &mut sink).unwrap();
    assert!(input.exists(), "input 帧应已落盘");

    let got = bridge.read_input(true, &mut sink).unwrap();
    assert_eq!(got.map(|v| v["seq"].clone()), Some(json!(1)));
    assert!(!input.exists(), "读后焚毁：input 帧应已删除");

    // 焚毁后再读 ⇒ 无帧。
    assert!(bridge.read_input(true, &mut sink).unwrap().is_none());

    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn 帧写入闸内写入被拒() {
    let dir = frame_dir("readonly");
    let (state, input) = frame_paths(&dir);
    let mut bridge = Bridge::new(&state, &input).unwrap();
    let mut sink = Dummy::default();

    bridge.set_readonly(true);
    let err = bridge
        .write_state(&json!({"turn": 1}), &mut sink)
        .unwrap_err();
    assert_matches!(err, Error::EventLogReadonly);
    let err = bridge
        .write_input(&json!({"seq": 1}), &mut sink)
        .unwrap_err();
    assert_matches!(err, Error::EventLogReadonly);
    assert!(!state.exists(), "闸内写入不得落盘");
    assert!(!input.exists(), "闸内写入不得落盘");

    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn 消费幂等闸跳过不高于水位的帧() {
    let dir = frame_dir("seq");
    let (state, input) = frame_paths(&dir);
    let mut bridge = Bridge::new(&state, &input).unwrap();
    let mut sink = Dummy::default();

    bridge
        .write_input(&json!({"seq": 5, "verb": "note", "value": 1}), &mut sink)
        .unwrap();
    let first = bridge.read_input(false, &mut sink).unwrap();
    assert!(first.is_some(), "首帧应生效");

    // 同 seq 再读（不焚毁）：seq 不大于已消费水位 ⇒ 跳过生效。
    let second = bridge.read_input(false, &mut sink).unwrap();
    assert!(second.is_none(), "seq 不大于水位应跳过生效");

    // 水位更高 ⇒ 生效。
    bridge
        .write_input(&json!({"seq": 6, "verb": "note", "value": 2}), &mut sink)
        .unwrap();
    let third = bridge.read_input(false, &mut sink).unwrap();
    assert!(third.is_some(), "更高 seq 应生效");

    fs::remove_dir_all(&dir).unwrap();
}
