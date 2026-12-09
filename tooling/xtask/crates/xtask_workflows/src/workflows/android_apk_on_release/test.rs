use super::*;

#[test]
fn the_s3_job_publishes_the_verified_apk() {
    let yaml = android_apk_on_release()
        .to_string()
        .expect("Android workflow");
    let workflow = crate::workflows::releases_s3::test::assert_publish_job(
        &yaml,
        "publish-s3",
        "android",
        "releases-s3-android",
    );
    let job = &workflow["jobs"]["publish-s3"];
    assert_eq!(job["needs"][0].as_str(), Some("build"));
    assert_eq!(
        job["steps"][0]["with"]["ref"].as_str(),
        Some("${{ github.ref }}")
    );
    assert_eq!(
        job["steps"][1]["with"]["name"].as_str(),
        Some("android-apk")
    );
    assert_eq!(
        workflow["jobs"]["publish"]["permissions"]["contents"].as_str(),
        Some("write")
    );
}
