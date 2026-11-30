# SQS queues: Datadog's SQS integration views, per queue, with the
# dead-letter queues on their own.
{ lib, aws }:
let
  inherit (aws) panel dim;
  byQueue =
    args:
    panel (
      {
        schema = "AWS/SQS,QueueName";
        label = dim "QueueName";
      }
      // args
    );
  # Every work queue; dead-letter queues are named *-dlq-<env>.
  work = "NOT dlq";
  dlq = "dlq";
in
aws.dashboard {
  uid = "aws-sqs";
  title = "AWS SQS queues";
  description = "Every SQS queue in the environment from CloudWatch: backlog, age of the oldest message, and flow in and out, as Datadog's SQS integration showed them. Dead-letter queues have their own row. SQS publishes every five minutes.";
  rows = [
    {
      title = "Work queues";
      panels = [
        (byQueue {
          title = "Oldest message age";
          description = "ApproximateAgeOfOldestMessage Maximum: how far behind the consumer is. The prod alerts page on email backfill above 3h and the other work queues above 2h.";
          metric = "ApproximateAgeOfOldestMessage";
          stat = "Maximum";
          terms = work;
          unit = "s";
          period = 300;
        })
        (byQueue {
          title = "Messages waiting";
          description = "ApproximateNumberOfMessagesVisible Maximum: backlog ready to receive.";
          metric = "ApproximateNumberOfMessagesVisible";
          stat = "Maximum";
          terms = work;
          period = 300;
        })
        (byQueue {
          title = "Messages in flight";
          description = "ApproximateNumberOfMessagesNotVisible Maximum: received and not yet deleted or timed out.";
          metric = "ApproximateNumberOfMessagesNotVisible";
          stat = "Maximum";
          terms = work;
          period = 300;
        })
        (byQueue {
          title = "Sent";
          description = "NumberOfMessagesSent per minute.";
          metric = "NumberOfMessagesSent";
          stat = "Sum";
          terms = work;
          per = "minute";
          period = 300;
        })
        (byQueue {
          title = "Deleted";
          description = "NumberOfMessagesDeleted per minute: messages consumers finished. Sent above deleted for long means a growing backlog.";
          metric = "NumberOfMessagesDeleted";
          stat = "Sum";
          terms = work;
          per = "minute";
          period = 300;
        })
        (byQueue {
          title = "Delayed";
          description = "ApproximateNumberOfMessagesDelayed Maximum: sent with a delay and not yet visible.";
          metric = "ApproximateNumberOfMessagesDelayed";
          stat = "Maximum";
          terms = work;
          period = 300;
        })
      ];
    }
    {
      title = "Dead-letter queues";
      panels = [
        (byQueue {
          title = "Messages in dead-letter queues";
          description = "ApproximateNumberOfMessagesVisible Maximum on *-dlq queues: messages that failed every retry.";
          metric = "ApproximateNumberOfMessagesVisible";
          stat = "Maximum";
          terms = dlq;
          period = 300;
          w = 12;
        })
        (byQueue {
          title = "Messages arriving in dead-letter queues";
          description = "NumberOfMessagesSent per minute on *-dlq queues. Datadog's DLQ monitor warns on any and alerts above 50 in 30 minutes.";
          metric = "NumberOfMessagesSent";
          stat = "Sum";
          terms = dlq;
          per = "minute";
          period = 300;
          w = 12;
        })
      ];
    }
    {
      title = "Consumers";
      collapsed = true;
      panels = [
        (byQueue {
          title = "Received";
          description = "NumberOfMessagesReceived per minute, retries included.";
          metric = "NumberOfMessagesReceived";
          stat = "Sum";
          terms = work;
          per = "minute";
          period = 300;
        })
        (byQueue {
          title = "Empty receives";
          description = "NumberOfEmptyReceives per minute: polls that returned nothing. SQS bills them like any request.";
          metric = "NumberOfEmptyReceives";
          stat = "Sum";
          terms = work;
          per = "minute";
          period = 300;
        })
        (byQueue {
          title = "Message size";
          description = "SentMessageSize Average.";
          metric = "SentMessageSize";
          stat = "Average";
          terms = work;
          unit = "bytes";
          period = 300;
        })
      ];
    }
  ];
}
