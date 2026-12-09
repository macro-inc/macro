use super::*;
use rdkafka::message::{Header, Headers, OwnedHeaders, OwnedMessage, Timestamp};

#[test]
fn kafka_record_keeps_payload_headers_and_commit_position() {
    let record = OwnedMessage::new(
        Some(vec![0, 1, 255]),
        Some(vec![255]),
        "macro.example".to_owned(),
        Timestamp::CreateTime(123),
        5,
        7,
        Some(OwnedHeaders::new().insert(Header {
            key: "traceparent",
            value: Some("trace-value"),
        })),
    );
    let payload_address = record.payload().unwrap().as_ptr();
    let wrapped = KafkaMessage::new(record);

    assert_eq!(MessageParts::key(&wrapped), None);
    assert_eq!(
        MessageParts::payload(&wrapped),
        Some([0, 1, 255].as_slice())
    );
    assert_eq!(
        MessageParts::payload(&wrapped).unwrap().as_ptr(),
        payload_address
    );
    assert_eq!(MessageParts::topic(&wrapped), "macro.example");
    assert_eq!(wrapped.partition(), 5);
    assert_eq!(wrapped.offset(), 7);
    assert_eq!(wrapped.timestamp(), Timestamp::CreateTime(123));
    let header = wrapped.headers().unwrap().get(0);
    assert_eq!(header.key, "traceparent");
    assert_eq!(header.value, Some("trace-value".as_bytes()));
}
