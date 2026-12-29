use std::cmp::Reverse;
use std::collections::BinaryHeap;

#[derive(Clone, Copy)]
pub(super) struct Edge {
    pub from: usize,
    pub to: usize,
    pub cost: i64,
}

impl Edge {
    fn reversed(self) -> Self {
        Self {
            from: self.to,
            to: self.from,
            ..self
        }
    }

    fn other(self, node: usize) -> usize {
        if node == self.from {
            self.to
        } else {
            self.from
        }
    }
}

struct Tree {
    links: Vec<Vec<usize>>,
    parent: Vec<(usize, usize)>,
    depth: Vec<usize>,
    price: Vec<i64>,
    order: Vec<usize>,
}

impl Tree {
    fn new(nodes: usize) -> Self {
        Self {
            links: vec![Vec::new(); nodes],
            parent: vec![(0, 0); nodes],
            depth: vec![0; nodes],
            price: vec![0; nodes],
            order: Vec::with_capacity(nodes),
        }
    }

    fn add(&mut self, id: usize, arc: Edge) {
        self.links[arc.from].push(id);
        self.links[arc.to].push(id);
    }

    fn remove(&mut self, id: usize, arc: Edge) {
        for node in [arc.from, arc.to] {
            let links = &mut self.links[node];
            let at = links.iter().position(|&link| link == id).unwrap();
            links.swap_remove(at);
        }
    }

    fn label(&mut self, arcs: &[Edge]) {
        self.order.clear();
        self.order.push(0);
        self.parent[0] = (0, usize::MAX);
        let mut next = 0;
        while next < self.order.len() {
            let node = self.order[next];
            next += 1;
            for &id in &self.links[node] {
                let arc = arcs[id];
                let child = arc.other(node);
                if child == self.parent[node].0 {
                    continue;
                }
                self.parent[child] = (node, id);
                self.depth[child] = self.depth[node] + 1;
                let sign = if node == arc.from { 1 } else { -1 };
                self.price[child] = self.price[node] + sign * arc.cost;
                self.order.push(child);
            }
        }
    }

    fn cycle(&self, edge: Edge, arcs: &[Edge], cycle: &mut Vec<CycleArc>) {
        cycle.clear();
        let (mut up, mut down) = (edge.to, edge.from);
        while up != down {
            if self.depth[up] >= self.depth[down] {
                let (parent, id) = self.parent[up];
                cycle.push(CycleArc {
                    id,
                    sign: if arcs[id].from == up { 1 } else { -1 },
                    order: (true, usize::MAX - self.depth[up]),
                });
                up = parent;
            } else {
                let (parent, id) = self.parent[down];
                cycle.push(CycleArc {
                    id,
                    sign: if arcs[id].to == down { 1 } else { -1 },
                    order: (false, self.depth[down]),
                });
                down = parent;
            }
        }
    }
}

struct CycleArc {
    id: usize,
    sign: i32,
    order: (bool, usize),
}

/// Minimum weighted L1 flow on a connected graph. Positive supply is net
/// outflow. Each edge is represented by two nonnegative uncapacitated arcs.
/// None means the pivot budget ran out before optimality was established.
pub(super) fn solve(edges: &[Edge], supply: &[i32], budget: usize) -> Option<Vec<i32>> {
    if supply.iter().all(|&b| b == 0) {
        return Some(vec![0; edges.len()]);
    }
    debug_assert_eq!(supply.iter().sum::<i32>(), 0);
    let arcs: Vec<_> = edges.iter().flat_map(|&e| [e, e.reversed()]).collect();

    // Start with the shortest-path spanning tree. Send each subtree's
    // surplus to its parent or receive its deficit from the parent.
    let mut outgoing = vec![Vec::new(); supply.len()];
    for (id, arc) in arcs.iter().enumerate() {
        outgoing[arc.from].push(id);
    }
    let mut distance = vec![i64::MAX; supply.len()];
    let mut predecessor = vec![0; supply.len()];
    let mut order = Vec::with_capacity(supply.len());
    let mut frontier = BinaryHeap::from([Reverse((0, 0))]);
    distance[0] = 0;
    while let Some(Reverse((cost, node))) = frontier.pop() {
        if cost != distance[node] {
            continue;
        }
        order.push(node);
        for &id in &outgoing[node] {
            let arc = arcs[id];
            let next = cost + arc.cost;
            if next < distance[arc.to] {
                distance[arc.to] = next;
                predecessor[arc.to] = id;
                frontier.push(Reverse((next, arc.to)));
            }
        }
    }
    debug_assert_eq!(order.len(), supply.len());
    let mut tree = Tree::new(supply.len());
    let mut flow = vec![0; arcs.len()];
    let mut balance = supply.to_vec();
    for &node in order[1..].iter().rev() {
        let down = predecessor[node];
        balance[arcs[down].from] += balance[node];
        let id = if balance[node] >= 0 { down ^ 1 } else { down };
        tree.add(id, arcs[id]);
        flow[id] = balance[node].abs();
    }

    let mut cycle = Vec::new();
    for iteration in 0..=budget {
        tree.label(&arcs);
        let mut entering = None;
        let mut best = 0;
        for (id, arc) in arcs.iter().enumerate() {
            let reduced = arc.cost + tree.price[arc.from] - tree.price[arc.to];
            if reduced < best {
                entering = Some(id);
                best = reduced;
            }
        }
        let Some(entering) = entering else {
            return Some(
                flow.as_chunks::<2>()
                    .0
                    .iter()
                    .map(|&[a, b]| a - b)
                    .collect(),
            );
        };
        if iteration == budget {
            return None;
        }

        tree.cycle(arcs[entering], &arcs, &mut cycle);
        // Take the last blocker in cycle order from the common ancestor.
        // The new tree then still permits flow toward the root from every node.
        let leaving = cycle
            .iter()
            .filter(|arc| arc.sign < 0)
            .min_by_key(|arc| (flow[arc.id], Reverse(arc.order)))
            .expect("an improving cycle needs a reverse tree arc")
            .id;
        let amount = flow[leaving];
        for arc in &cycle {
            flow[arc.id] += arc.sign * amount;
        }
        flow[entering] = amount;
        tree.remove(leaving, arcs[leaving]);
        tree.add(entering, arcs[entering]);
    }
    unreachable!()
}

#[cfg(test)]
mod tests {
    use super::{Edge, solve};

    #[test]
    fn an_exhausted_budget_does_not_return_a_feasible_but_wrong_cut() {
        let edges = [(0, 1), (0, 2), (1, 2)].map(|(from, to)| Edge { from, to, cost: 1 });
        assert!(solve(&edges, &[0, 1, -1], 0).is_none());
        assert_eq!(solve(&edges, &[0, 1, -1], 1), Some(vec![0, 0, 1]));
    }

    #[test]
    fn matches_exhaustive_integer_flows_with_multiple_charges() {
        let ends = [(0, 1), (0, 2), (1, 2), (1, 3), (2, 3)];
        let supply = [2, -1, 1, -2];
        for seed in 0..81 {
            let edges: Vec<_> = ends
                .iter()
                .enumerate()
                .map(|(i, &(from, to))| Edge {
                    from,
                    to,
                    cost: 1 + ((seed + 17) * (19 + 11 * i) % (5 + 2 * i)) as i64,
                })
                .collect();
            let objective = |flow: &[i32]| {
                let mut out = [0; 4];
                let mut total = 0;
                for (edge, &f) in edges.iter().zip(flow) {
                    out[edge.from] += f;
                    out[edge.to] -= f;
                    total += edge.cost * i64::from(f.abs());
                }
                (out == supply).then_some(total)
            };
            let mut optimal = i64::MAX;
            for a in -3..=3 {
                for b in -3..=3 {
                    for c in -3..=3 {
                        for d in -3..=3 {
                            for e in -3..=3 {
                                optimal =
                                    optimal.min(objective(&[a, b, c, d, e]).unwrap_or(i64::MAX));
                            }
                        }
                    }
                }
            }
            let got = solve(&edges, &supply, 100).unwrap();
            assert_eq!(objective(&got), Some(optimal), "seed {seed}: {got:?}");
        }
    }
}
