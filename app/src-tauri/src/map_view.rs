//! マップ (spec 15) — 訪問済み + 1 歩先の有向グラフ (engine 無改修の派生表示)。

use gm_core::{GameState, Scenario};
use harness::TurnLog;
use serde::Serialize;

use crate::views::normalize;

/// マップの 1 ノード (ロケーション)。`visited=false` は frontier (未踏の1歩先)。
/// **名前は未踏でも出す** (2026-09-09 ユーザー決定 — リスト表示では「行ける場所が在る」ことを
/// 示すのが主目的で、名前が「？」だと何が在るのか分からない)。**中身 (description/image) は
/// 伏せたまま** = 名前は道しるべ、説明はその場所の内容そのものでネタバレの重さが違う。
#[derive(Serialize)]
pub(crate) struct MapNode {
    pub(crate) id: String,
    /// 表示名 (Location.title、空なら frontend が id へフォールバック)。**未踏でも出す**。
    pub(crate) title: String,
    /// 場所の説明 (クリックで詳細に出す)。frontier は空 = 中身は伏せる (未踏)。
    pub(crate) description: String,
    /// 場所の画像の**アセット ID** (Location.image。解決は各クライアントが `resolve_asset_path`)。
    /// visited かつ Location.image があるときのみ。frontier は None。
    pub(crate) image: Option<String>,
    /// 現在地か。
    pub(crate) current: bool,
    /// 訪問済みか (false = frontier = 未踏の1歩先。frontend は名前を薄く描く)。
    pub(crate) visited: bool,
}

/// マップの 1 辺 (有向の出口)。`locked=true` は gate 未達 (🔒・今は通れない)。
#[derive(Serialize)]
pub(crate) struct MapEdge {
    pub(crate) from: String,
    pub(crate) to: String,
    pub(crate) locked: bool,
}

/// 右ペインのマップ view (spec 15)。
#[derive(Serialize)]
pub(crate) struct MapView {
    pub(crate) nodes: Vec<MapNode>,
    pub(crate) edges: Vec<MapEdge>,
}

/// 訪問済み + その1歩先だけを描く有向グラフを組む (可視範囲=霧、ユーザー確定)。
/// **engine 無改修の派生**: `Scenario.exits` (グラフ) + `GameState` (現在地・Gate::eval) +
/// chronicle (`TurnLog.location`=訪問済み) から導く。訪問済みは history 由来ゆえ正本に
/// `visited` を足さない。gate 評価は既存 `Gate::eval`。
///
/// - visited = {start, 現在地} ∪ {history の location}、現 scenario の location に限定
///   (campaign 遷移で前モジュールの location が history に残るのを除外)。
/// - frontier = visited の各出口先 (1歩先・**未訪問でも名前を出す**・中身は伏せる)。奥は霧。
/// - edges = visited ノードの exits のみ (frontier からの辺は描かない = その先は霧)。
pub(crate) fn map_view(scenario: &Scenario, state: &GameState, history: &[TurnLog]) -> MapView {
    use std::collections::BTreeSet;
    // 訪問済み: 現 scenario に実在する location のみ採る (幻ノード・他モジュールを除外)。
    let mut visited: BTreeSet<String> = BTreeSet::new();
    let mark = |id: &str, set: &mut BTreeSet<String>| {
        if scenario.location(id).is_some() {
            set.insert(id.to_string());
        }
    };
    mark(&scenario.start, &mut visited);
    mark(&state.location, &mut visited);
    for log in history {
        if !log.location.is_empty() {
            mark(&log.location, &mut visited);
        }
    }
    // visited から出る辺を集め、行き先の未訪問を frontier (1歩先) に積む。
    let mut frontier: BTreeSet<String> = BTreeSet::new();
    let mut edges: Vec<MapEdge> = Vec::new();
    for from in &visited {
        let Some(loc) = scenario.location(from) else { continue };
        for exit in &loc.exits {
            // 行き先が現 scenario に無いなら描かない (幻ノードを作らない)。
            if scenario.location(&exit.to).is_none() {
                continue;
            }
            if !visited.contains(&exit.to) {
                frontier.insert(exit.to.clone());
            }
            edges.push(MapEdge {
                from: from.clone(),
                to: exit.to.clone(),
                locked: !exit.gate.eval(state, scenario),
            });
        }
    }
    // ノード = visited ∪ frontier (両者は互いに素)。決定論順 (visited→frontier、各キー昇順)。
    // **名前は未踏でも載せ、中身 (説明・画像) は訪問済みだけ** (2026-09-09 ユーザー決定)。
    // 霧の境界は変わらない — 2 歩以上先はそもそも nodes に入らない。ここで開けたのは
    // 「隣に何という場所が在るか」だけで、「そこに何が在るか」は依然として伏せている。
    let node = |id: &String, is_visited: bool| {
        let loc = scenario.location(id);
        let title = loc
            .map(|l| if l.title.is_empty() { id.clone() } else { l.title.clone() })
            .unwrap_or_else(|| id.clone());
        let (description, image) = if is_visited {
            (
                loc.map(|l| normalize(&l.description)).unwrap_or_default(),
                // spec 23 Phase A: アセット ID をそのまま運ぶ (解決は frontend)。
                loc.and_then(|l| l.image.clone()),
            )
        } else {
            (String::new(), None)
        };
        MapNode {
            id: id.clone(),
            title,
            description,
            image,
            current: *id == state.location,
            visited: is_visited,
        }
    };
    let nodes = visited
        .iter()
        .map(|id| node(id, true))
        .chain(frontier.iter().map(|id| node(id, false)))
        .collect();
    MapView { nodes, edges }
}

#[cfg(test)]
mod tests {
    /// 【マップ PoC (2026-07-16, spec 15)】可視範囲=霧: 訪問済み (a,b) とその1歩先 (c) だけ
    /// 出し、その先 (d) は霧で出さない。辺は visited ノードから出るものだけ (c→d は描かない)。
    #[test]
    fn map_view_shows_visited_and_one_hop_frontier_hiding_the_rest() {
        let sc = gm_core::Scenario::from_yaml(concat!(
            "title: t\nstart: a\n",
            "locations:\n",
            "  a: { description: d, items: {}, exits: [ { to: b } ] }\n",
            "  b: { description: d, items: {}, exits: [ { to: c } ] }\n",
            "  c: { description: d, items: {}, exits: [ { to: d } ] }\n",
            "  d: { description: d, items: {}, exits: [] }\n",
            "goal: { kind: always }\n"
        ))
        .unwrap();
        let mut s = sc.initial_state(1);
        s.location = "a".into();
        // 過去に b を通った記録 (現在地は a に戻っている)。
        let history =
            vec![harness::TurnLog { turn: 1, location: "b".into(), ..Default::default() }];
        let m = super::map_view(&sc, &s, &history);

        let ids: std::collections::BTreeSet<&str> =
            m.nodes.iter().map(|n| n.id.as_str()).collect();
        assert!(ids.contains("a") && ids.contains("b"), "訪問済み a,b は出る");
        assert!(ids.contains("c"), "1歩先 c は名前だけ出る (frontier)");
        assert!(!ids.contains("d"), "その先 d は霧 = 出さない");

        let a = m.nodes.iter().find(|n| n.id == "a").unwrap();
        assert!(a.current && a.visited, "a は現在地かつ訪問済み");
        let c = m.nodes.iter().find(|n| n.id == "c").unwrap();
        assert!(!c.visited && !c.current, "c は未踏 (frontier)");
        // 2026-09-09 ユーザー決定: 未踏でも**名前は出す** (リストで「行ける場所が在る」を示す)。
        // 伏せるのは中身 (説明・画像) だけ — 名前は道しるべ、説明はネタバレの重さが違う。
        assert_eq!(c.title, "c", "未踏でも名前は出す (title 空なら id へフォールバック)");
        assert!(
            c.description.is_empty() && c.image.is_none(),
            "未踏の中身 (説明・画像) は伏せたまま"
        );
        assert!(!a.title.is_empty() && a.description == "d", "訪問済みは名前と説明を持つ");

        // 辺は visited (a,b) から出るものだけ。c→d は描かない (c は frontier)。
        assert!(m.edges.iter().any(|e| e.from == "a" && e.to == "b"));
        assert!(m.edges.iter().any(|e| e.from == "b" && e.to == "c"));
        assert!(!m.edges.iter().any(|e| e.from == "c"), "frontier からの辺は描かない");
    }

    /// 【マップ PoC】gate 未達の出口は locked (🔒)、現在地は current。
    #[test]
    fn map_view_marks_locked_exits_and_current() {
        let sc = gm_core::Scenario::from_yaml(concat!(
            "title: t\nstart: a\n",
            "locations:\n",
            "  a: { description: d, items: {}, exits: [ { to: b, gate: { kind: flag_is, key: open, value: true } } ] }\n",
            "  b: { description: d, items: {}, exits: [] }\n",
            "goal: { kind: always }\n"
        ))
        .unwrap();
        let s = sc.initial_state(1); // 現在地 a、flag open は未設定 (=false)。
        let m = super::map_view(&sc, &s, &[]);

        let e = m.edges.iter().find(|e| e.from == "a" && e.to == "b").expect("a→b がある");
        assert!(e.locked, "gate (flag open=true) 未達なので locked (🔒)");
        assert!(m.nodes.iter().find(|n| n.id == "a").unwrap().current, "a が現在地");
    }
}
