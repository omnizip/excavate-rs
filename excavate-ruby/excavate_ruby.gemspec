# frozen_string_literal: true

require_relative "lib/excavate_ruby/version"

Gem::Specification.new do |spec|
  spec.name = "excavate_ruby"
  spec.version = ExcavateRuby::VERSION
  spec.platform = Gem::Platform::RUBY

  spec.authors = ["Ribose Inc."]
  spec.email = ["open.source@ribose.com"]

  spec.summary = "Native Rust extension for the excavate gem."
  spec.description = "Magnus/rb-sys extension exposing the Rust excavate extraction " \
                     "(zip/tar/gzip/xz/cpio/rpm/xar/OLE/CAB/7z single-level flows with " \
                     "composite gz/xz chaining and CAB-SFX fallback) to Ruby as " \
                     "Excavate::Native. The Ruby excavate gem uses it when available and " \
                     "falls back to its pure-Ruby extractors otherwise."
  spec.homepage = "https://github.com/omnizip/excavate-rs"
  spec.license = "MIT OR Apache-2.0"

  spec.metadata = {
    "bug_tracker_uri" => "https://github.com/omnizip/excavate-rs/issues",
    "homepage_uri" => "https://github.com/omnizip/excavate-rs",
    "source_code_uri" => "https://github.com/omnizip/excavate-rs",
    "rubygems_mfa_required" => "true",
  }

  spec.extensions = ["ext/excavate_ruby/extconf.rb"]

  spec.files = Dir.glob("{lib,ext}/**/*") + %w[
    excavate_ruby.gemspec
  ]
  spec.files.reject! { |f| File.directory?(f) }
  spec.files.reject! { |f| f.include?("/target/") || f.start_with?("target/") }
  # Compiled artifacts never ship in the source gem.
  spec.files.reject! { |f| f =~ %r{\.(dll|so|dylib|lib|bundle)\Z} }
  spec.require_paths = ["lib"]

  spec.required_ruby_version = ">= 3.2.0"
end
