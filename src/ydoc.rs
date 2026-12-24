//! 学习通富文本笔记的 Yjs（ydoc）编码。
//!
//! 编辑器保存时并不用 HTTP 字段传正文，而是把 ProseMirror 的 Yjs 文档
//! 以 base64 放进 `coopResource`：
//!
//! ```text
//! Y.Doc
//! ├── docInfo   (Y.Map)        title
//! └── prosemirror (Y.XmlFragment)
//!      └── <paragraph>正文</paragraph>
//! ```
//!
//! 服务端把 `coopResource` 当作整篇快照（实测覆盖而非合并），所以更新
//! 直接重新编码一份完整状态即可，不需要远程 doc 的 item id。
use yrs::types::xml::XmlIn;
use yrs::{Doc, Map, ReadTxn, StateVector, Transact, XmlElementPrelim, XmlFragment, XmlTextPrelim};

/// 构造一篇笔记的 Yjs v1 全量状态（与编辑器保存的字节格式一致）。
pub fn build_update(title: &str, text: &str) -> Vec<u8> {
    let doc = Doc::new();
    // 根类型必须先取（get_or_insert_* 内部要写事务），再开事务，否则死锁
    let info = doc.get_or_insert_map("docInfo");
    let frag = doc.get_or_insert_xml_fragment("prosemirror");
    {
        let mut txn = doc.transact_mut();
        info.insert(&mut txn, "title", title.to_string());
        let para = XmlElementPrelim::new("paragraph", [XmlIn::from(XmlTextPrelim::new(text))]);
        frag.insert(&mut txn, 0, para);
    }
    let txn = doc.transact();
    txn.encode_state_as_update_v1(&StateVector::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_state_update() {
        let bytes = build_update("标题", "正文 hello");
        assert_eq!(bytes.first().copied(), Some(1));
        assert!(bytes.len() > 20);
    }
}
