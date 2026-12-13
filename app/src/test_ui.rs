use nsh_core::{MountBatch, MountItem, NodeId};

pub(crate) fn text_node(batch: &MountBatch, label: &str) -> Option<NodeId> {
    batch.items.iter().find_map(|item| {
        if let MountItem::Text { id, text, .. } = item
            && &*text.text == label
        {
            Some(*id)
        } else {
            None
        }
    })
}

pub(crate) fn parent(batch: &MountBatch, node: NodeId) -> Option<NodeId> {
    batch.items.iter().find_map(|item| {
        if let MountItem::Insert { parent, child, .. } = item
            && *child == node
        {
            Some(*parent)
        } else {
            None
        }
    })
}

pub(crate) fn text_bounds(batch: &MountBatch, label: &str) -> nsh_core::Bounds<nsh_core::Points> {
    let frame = |node| {
        batch.items.iter().find_map(|item| {
            if let MountItem::Frame { id, frame } = item
                && *id == node
            {
                Some(*frame)
            } else {
                None
            }
        })
    };
    let mut node = text_node(batch, label).unwrap();
    let mut bounds = frame(node).unwrap();
    while let Some(outer) = parent(batch, node) {
        if let Some(f) = frame(outer) {
            bounds.origin.x.0 += f.origin.x.0;
            bounds.origin.y.0 += f.origin.y.0;
        }
        node = outer;
    }
    bounds
}
