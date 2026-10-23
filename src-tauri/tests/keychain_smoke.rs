#[test]
#[ignore = "会向登录钥匙串写入并删除一条临时标记"]
fn keychain_round_trip() {
    yun115_lib::keychain::smoke_test().expect("钥匙串读写失败");
}
