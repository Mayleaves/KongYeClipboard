//! Offline, conservative filtering of the query in one copied HTTP(S) URL.
//! Never reserialize a URL: the spelling/order of retained fields can matter.
use reqwest::Url;

fn domain(host: &str, root: &str) -> bool {
    host == root || host.strip_suffix(root).is_some_and(|prefix| prefix.ends_with('.'))
}

fn protected(key: &str) -> bool {
    matches!(key, "sig" | "sign" | "signature" | "auth_key" | "authkey" | "auth_token"
        | "access_token" | "token" | "id_token" | "ossaccesskeyid" | "awsaccesskeyid"
        | "key-pair-id" | "policy" | "w_rid" | "wssecret" | "x-sign" | "oauth_signature"
        | "redirect_uri" | "code_challenge" | "client_secret" | "security-token")
        || key.starts_with("x-amz-") || key.starts_with("x-oss-") || key.starts_with("x-goog-")
}

fn tracker(host: &str, path: &str, key: &str) -> bool {
    if key.starts_with("utm_") || matches!(key, "spm" | "spm_id_from" | "gclid" | "dclid"
        | "fbclid" | "msclkid" | "twclid" | "ttclid" | "gbraid" | "wbraid" | "igshid"
        | "mc_cid" | "mc_eid") {
        return true;
    }

    if domain(host, "bilibili.com") || domain(host, "b23.tv") || domain(host, "bilibili.tv") {
        let video = path.starts_with("/video/") || path.starts_with("/bangumi/play/")
            || domain(host, "b23.tv");
        return matches!(key, "vd_source" | "share_source" | "share_medium" | "share_plat"
            | "share_session_id" | "share_tag" | "share_from" | "from_source" | "from_spmid"
            | "spmid" | "bbid" | "buvid" | "unique_k" | "bsource" | "is_story_h5"
            | "visit_id" | "launch_id" | "web_location" | "live_from" | "seid")
            || (video && matches!(key, "mid" | "ts" | "timestamp" | "up_id" | "plat_id" | "from"));
    }
    if ["taobao.com", "tmall.com", "tmall.hk", "tb.cn", "1688.com", "aliexpress.com"]
        .iter().any(|root| domain(host, root))
    {
        return matches!(key, "scm" | "scm_id" | "scm-url" | "scm_url" | "pvid" | "abbucket"
            | "ali_trackid" | "ali_track_id" | "ali_refid" | "algo_pvid" | "algo_exp_id"
            | "ut_sk" | "un_site" | "sp_tk" | "share_crt_v" | "share_source" | "pricetid"
            | "track_id" | "trackid" | "clickid" | "click_id" | "traceid" | "trace_id");
    }
    if ["jd.com", "jd.hk", "jingdong.com", "3.cn"].iter().any(|root| domain(host, root)) {
        return matches!(key, "jxsid" | "jd_pop" | "jdclick" | "jd_traceid" | "clickid"
            | "unionid" | "union_id" | "ad_od" | "pc_source" | "gx" | "gxd" | "cu"
            | "share_source" | "shareuserid" | "shareuser" | "jda" | "jdb" | "jdc"
            | "jdv" | "__jda" | "__jdb" | "__jdc" | "__jdv");
    }
    if ["yangkeduo.com", "pinduoduo.com", "pdd.cn"].iter().any(|root| domain(host, root)) {
        return key.starts_with("_x_share_") || matches!(key, "refer_page_name" | "refer_page_id"
            | "refer_page_sn" | "_x_sessn_id" | "_x_src" | "share_uid" | "share_user_id"
            | "share_source" | "share_type" | "share_id" | "_x_click_id");
    }
    if ["amazon.com", "amazon.cn", "amazon.co.jp", "amazon.co.uk", "amazon.de", "amazon.ca",
        "amazon.fr", "amazon.es", "amazon.it", "amazon.com.au", "amazon.in"]
        .iter().any(|root| domain(host, root))
    {
        return key.starts_with("pf_rd_") || matches!(key, "tag" | "ref_" | "ref" | "linkcode"
            | "linkid" | "ascsubtag" | "creativeasin" | "camp" | "creative" | "pd_rd_i"
            | "pd_rd_r" | "pd_rd_w" | "pd_rd_wg");
    }
    false
}

pub(super) fn clean_link(text: &str) -> Option<String> {
    let url = text.trim();
    let (before_fragment, fragment) = url.split_at(url.find('#').unwrap_or(url.len()));
    let (base, query) = before_fragment.split_once('?')?;
    let www = base.get(..4).is_some_and(|s| s.eq_ignore_ascii_case("www."));
    let authority = if www {
        base
    } else {
        let (scheme, authority) = base.split_once("://")?;
        if !scheme.eq_ignore_ascii_case("https") && !scheme.eq_ignore_ascii_case("http") {
            return None;
        }
        authority
    };
    if authority.is_empty() || authority.starts_with('/') || url.contains('\\')
        || url.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return None;
    }

    let parsed = if www { Url::parse(&format!("https://{url}")) } else { Url::parse(url) }.ok()?;
    if !parsed.username().is_empty() || parsed.password().is_some() { return None; }
    let host = parsed.host_str()?.trim_end_matches('.');
    let mut changed = false;
    let mut kept = Vec::new();
    for field in query.split('&') {
        let key = field.split_once('=').map_or(field, |(name, _)| name);
        let key = urlencoding::decode(key).ok()?.to_ascii_lowercase();
        if protected(&key) { return None; }
        if tracker(host, parsed.path(), &key) {
            changed = true;
        } else if !field.is_empty() {
            kept.push(field);
        }
    }
    if !changed { return None; }

    let (prefix, rest) = text.split_at(text.len() - text.trim_start().len());
    let suffix = &rest[url.len()..];
    let separator = if kept.is_empty() { "" } else { "?" };
    Some(format!("{prefix}{base}{separator}{}{fragment}{suffix}", kept.join("&")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_bytes_repeated_keys_fragments_and_nested_queries() {
        let cases = [
            ("https://Example.COM:443/a%2fb?UTM_Source=news&q=a+b&q=%20&spm=abc&empty=&flag#part",
             "https://Example.COM:443/a%2fb?q=a+b&q=%20&empty=&flag#part"),
            ("  www.example.org?a=1&%75tm_campaign=广告&SPM=x\r\n", "  www.example.org?a=1\r\n"),
            ("https://example.org/?utm_content=x#section?utm_source=x", "https://example.org/#section?utm_source=x"),
            ("http://example.org?p=https%3A%2F%2Fsite%3Futm_source%3Dtest&fbclid=1",
             "http://example.org?p=https%3A%2F%2Fsite%3Futm_source%3Dtest"),
            ("https://例子.测试/商品?utm_medium=app&spm=xyz", "https://例子.测试/商品"),
        ];
        for (input, expected) in cases {
            assert_eq!(clean_link(input).as_deref(), Some(expected));
            assert_eq!(clean_link(expected), None);
        }
    }

    #[test]
    fn keeps_video_position_sku_coupon_and_group_order() {
        for (input, expected) in [
            ("https://www.bilibili.com/video/BV1ABC/?p=2&spm_id_from=abc&vd_source=xx&t=90&share_source=qq&share_medium=a&share_session_id=b&share_tag=c&mid=x&timestamp=99#reply",
             "https://www.bilibili.com/video/BV1ABC/?p=2&t=90#reply"),
            ("https://b23.tv/xx?share_plat=ios&unique_k=xx&t=2", "https://b23.tv/xx?t=2"),
            ("https://item.taobao.com/item.htm?spm=a&id=123&skuId=456&scm=x&pvid=y&couponId=9",
             "https://item.taobao.com/item.htm?id=123&skuId=456&couponId=9"),
            ("https://detail.tmall.com/item.htm?id=12&ali_trackid=t&skuId=4",
             "https://detail.tmall.com/item.htm?id=12&skuId=4"),
            ("https://item.jd.com/123.html?cu=x&jxsid=abc&sku=1&area=11&%55tm_term=x",
             "https://item.jd.com/123.html?sku=1&area=11"),
            ("https://mobile.yangkeduo.com/goods.html?goods_id=1&_x_share_id=x&refer_page_sn=123&group_order_id=42",
             "https://mobile.yangkeduo.com/goods.html?goods_id=1&group_order_id=42"),
            ("https://www.amazon.com/dp/example?tag=x&th=1&psc=1&ref_=abc",
             "https://www.amazon.com/dp/example?th=1&psc=1"),
        ] {
            assert_eq!(clean_link(input).as_deref(), Some(expected));
        }
    }

    #[test]
    fn skips_signatures_prose_non_web_urls_and_unrelated_hosts() {
        for input in [
            "https://a.example/path#fragment?utm_source=x",
            "https://a.example/path?utm_source=x&X-Amz-Signature=abc",
            "https://a.example/path?sig=a&spm=b",
            "https://a.example/?%73ignature=a&utm_medium=x",
            "https://user:pass@example.org/?utm_term=x",
            "看这里 https://a.example/?utm_source=x",
            "https://a.example/?utm_source=x\nhttps://b.example/?spm=y",
            "ftp://example.org/?spm=a", "https:///example.org/?spm=x",
            "https://bilibili.com.evil.test/?vd_source=1&from=2&share_source=x",
            "https://nottaobao.com/?scm=1&pvid=1", "https://example.org/?id=4&tag=x&ref=123",
            "https://space.bilibili.com/?mid=123",
        ] {
            assert_eq!(clean_link(input), None, "{input}");
        }
    }
}
