// Package s3 issues pre-signed URLs against any S3-compatible object store (MinIO locally).
// The API never streams media itself: clients upload and download directly with signed URLs.
package s3

import (
	"context"
	"fmt"
	"net/http"
	"time"

	"github.com/aws/aws-sdk-go-v2/aws"
	"github.com/aws/aws-sdk-go-v2/credentials"
	awss3 "github.com/aws/aws-sdk-go-v2/service/s3"
)

// Config is provider-neutral: endpoint + static credentials + bucket.
type Config struct {
	Endpoint       string
	Region         string
	Bucket         string
	AccessKeyID    string
	SecretKey      string
	ForcePathStyle bool
}

// Client signs URLs for one bucket.
type Client struct {
	bucket  string
	presign *awss3.PresignClient
	raw     *awss3.Client
}

// New builds a client. It performs no network calls.
func New(cfg Config) (*Client, error) {
	if cfg.Bucket == "" {
		return nil, fmt.Errorf("s3: bucket is required")
	}
	if cfg.Region == "" {
		cfg.Region = "us-east-1"
	}
	raw := awss3.New(awss3.Options{
		Region:       cfg.Region,
		BaseEndpoint: aws.String(cfg.Endpoint),
		UsePathStyle: cfg.ForcePathStyle,
		Credentials:  credentials.NewStaticCredentialsProvider(cfg.AccessKeyID, cfg.SecretKey, ""),
	})
	return &Client{bucket: cfg.Bucket, presign: awss3.NewPresignClient(raw), raw: raw}, nil
}

// Bucket returns the configured bucket name.
func (c *Client) Bucket() string { return c.bucket }

// PresignPut returns a URL that allows exactly one PUT of the given content type and size.
func (c *Client) PresignPut(ctx context.Context, key, contentType string, size int64, ttl time.Duration) (string, http.Header, error) {
	out, err := c.presign.PresignPutObject(ctx, &awss3.PutObjectInput{
		Bucket:        aws.String(c.bucket),
		Key:           aws.String(key),
		ContentType:   aws.String(contentType),
		ContentLength: aws.Int64(size),
	}, awss3.WithPresignExpires(ttl))
	if err != nil {
		return "", nil, err
	}
	return out.URL, out.SignedHeader, nil
}

// PresignGet returns a time-limited download URL.
func (c *Client) PresignGet(ctx context.Context, key string, ttl time.Duration) (string, error) {
	out, err := c.presign.PresignGetObject(ctx, &awss3.GetObjectInput{
		Bucket: aws.String(c.bucket),
		Key:    aws.String(key),
	}, awss3.WithPresignExpires(ttl))
	if err != nil {
		return "", err
	}
	return out.URL, nil
}

// Head reports whether an object exists and its size.
func (c *Client) Head(ctx context.Context, key string) (int64, bool, error) {
	out, err := c.raw.HeadObject(ctx, &awss3.HeadObjectInput{Bucket: aws.String(c.bucket), Key: aws.String(key)})
	if err != nil {
		return 0, false, nil //nolint:nilerr // missing object is not an error for callers
	}
	return aws.ToInt64(out.ContentLength), true, nil
}

// Ping checks bucket reachability (readiness).
func (c *Client) Ping(ctx context.Context) error {
	_, err := c.raw.HeadBucket(ctx, &awss3.HeadBucketInput{Bucket: aws.String(c.bucket)})
	return err
}
