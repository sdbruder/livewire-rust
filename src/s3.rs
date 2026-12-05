//! The S3 bucket lifecycle that expires temporary uploads, which
//! `livewire:configure-s3-upload-cleanup` writes.

use laravel::config::filesystems::{DiskConfig, Filesystems, S3Disk};
use laravel::storage::Disk;

use crate::config::LivewireConfig;

/// What the command found in the bucket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cleanup {
    /// A rule for the prefix already exists.
    AlreadyConfigured,
    /// The rule was added and the bucket lifecycle written.
    Configured,
}

/// Returns the S3 disk behind the configuration, or the upstream "not an S3 driver" message.
///
/// # Errors
///
/// Fails when the configured disk is missing or is not S3-backed.
pub fn s3_disk<'a>(config: &LivewireConfig, filesystems: &'a Filesystems) -> Result<&'a S3Disk, String> {
    let name = config
        .temporary_file_upload
        .disk
        .as_deref()
        .unwrap_or(&filesystems.default);

    match filesystems.disks.get(name) {
        Some(DiskConfig::S3(disk)) => Ok(disk),
        _ => Err(
            "Configuration ['livewire.temporary_file_upload.disk'] is not set to a disk with an S3 driver.".to_owned(),
        ),
    }
}

/// The prefix whose objects expire after a day.
#[must_use]
pub fn prefix(config: &LivewireConfig) -> String {
    format!("{}/", crate::uploads::temporary_directory(config))
}

/// The disk that holds temporary uploads, for an S3-backed configuration.
///
/// # Errors
///
/// Fails when the disk is not configured or not S3-backed.
pub fn temporary_disk(config: &LivewireConfig, filesystems: &Filesystems) -> Result<Disk, String> {
    s3_disk(config, filesystems)?;
    let name = config
        .temporary_file_upload
        .disk
        .as_deref()
        .unwrap_or(&filesystems.default);

    laravel::storage::disk(name).map_err(|error| error.to_string())
}

#[cfg(feature = "s3")]
mod lifecycle {
    use aws_sdk_s3::config::{Credentials, Region};
    use aws_sdk_s3::types::{
        BucketLifecycleConfiguration, ExpirationStatus, LifecycleExpiration, LifecycleRule, LifecycleRuleFilter,
    };

    use super::{Cleanup, LivewireConfig, S3Disk, prefix};

    #[allow(deprecated, reason = "existing buckets may still carry the legacy Prefix rule field")]
    fn rule_matches(rule: &LifecycleRule, prefix: &str) -> bool {
        rule.filter().and_then(|filter| filter.prefix()) == Some(prefix) || rule.prefix() == Some(prefix)
    }

    /// Adds a one-day expiry rule for the temporary-upload prefix, keeping existing rules.
    ///
    /// # Errors
    ///
    /// Fails when the bucket cannot be read or written, or when the lifecycle is malformed.
    pub async fn configure(config: &LivewireConfig, disk: &S3Disk) -> Result<Cleanup, String> {
        let mut loader =
            aws_config::defaults(aws_config::BehaviorVersion::latest()).region(Region::new(disk.region.clone()));

        if let Some(endpoint) = &disk.endpoint {
            loader = loader.endpoint_url(endpoint.clone());
        }

        let sdk = loader.load().await;
        let mut builder = aws_sdk_s3::config::Builder::from(&sdk).force_path_style(disk.path_style);

        if let Some(credentials) = &disk.credentials {
            builder = builder.credentials_provider(Credentials::new(
                credentials.access_key.clone(),
                credentials.secret_key.clone(),
                credentials.session_token.clone(),
                None,
                "livewire",
            ));
        }

        let client = aws_sdk_s3::Client::from_conf(builder.build());
        let prefix = prefix(config);

        let existing = client
            .get_bucket_lifecycle_configuration()
            .bucket(disk.bucket.clone())
            .send()
            .await
            .ok()
            .map(|output| output.rules().to_vec())
            .unwrap_or_default();

        if existing.iter().any(|rule| rule_matches(rule, &prefix)) {
            return Ok(Cleanup::AlreadyConfigured);
        }

        let filter = LifecycleRuleFilter::builder().prefix(prefix.clone()).build();
        let expiration = LifecycleExpiration::builder().days(1).build();
        let rule = LifecycleRule::builder()
            .id(format!("livewire-cleanup-{prefix}"))
            .filter(filter)
            .expiration(expiration)
            .status(ExpirationStatus::Enabled)
            .build()
            .map_err(|error| error.to_string())?;

        let mut rules = existing;
        rules.push(rule);

        let configuration = BucketLifecycleConfiguration::builder()
            .set_rules(Some(rules))
            .build()
            .map_err(|error| error.to_string())?;

        client
            .put_bucket_lifecycle_configuration()
            .bucket(disk.bucket.clone())
            .lifecycle_configuration(configuration)
            .send()
            .await
            .map_err(|error| error.to_string())?;

        Ok(Cleanup::Configured)
    }
}

/// Adds the expiry rule through the S3 API.
///
/// # Errors
///
/// Fails when the build has no S3 support, when the configured disk is not S3-backed, or when the
/// bucket rejects the change.
#[cfg(feature = "s3")]
pub async fn configure(config: &LivewireConfig, disk: &S3Disk) -> Result<Cleanup, String> {
    lifecycle::configure(config, disk).await
}

/// Adds the expiry rule, or reports that this build has no S3 support.
///
/// # Errors
///
/// Fails when this build has no S3 support or the configured disk is not S3-backed.
#[cfg(not(feature = "s3"))]
pub async fn configure(_config: &LivewireConfig, _disk: &S3Disk) -> Result<Cleanup, String> {
    Err("this build has no S3 support: enable the `s3` feature of `livewire-rust` to configure the bucket".to_owned())
}

#[cfg(test)]
mod tests {
    use super::{prefix, s3_disk};
    use crate::config::LivewireConfig;
    use laravel::config::filesystems::{Filesystems, S3Disk};

    #[test]
    fn the_prefix_is_the_temporary_directory_with_a_slash() {
        let config = LivewireConfig::default();
        assert_eq!(prefix(&config), "livewire-tmp/");
    }

    #[test]
    fn a_non_s3_disk_reports_the_upstream_message() {
        let config = LivewireConfig::default();
        let filesystems = Filesystems::default();
        let error = s3_disk(&config, &filesystems).expect_err("the local disk is not S3");
        assert!(error.contains("not set to a disk with an S3 driver"), "{error}");
    }

    #[test]
    fn an_s3_disk_is_found_by_name() {
        let mut config = LivewireConfig::default();
        config.temporary_file_upload.disk = Some("uploads".to_owned());

        let mut filesystems = Filesystems::default();
        filesystems.add_disk("uploads", S3Disk::new("bucket", "eu-west-1"));

        assert_eq!(s3_disk(&config, &filesystems).expect("an S3 disk").bucket, "bucket");
    }
}
