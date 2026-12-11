# frozen_string_literal: true

require_relative "excavate_ruby/version"

# The compiled extension defines Excavate::Native (detect + extract).
# The Ruby excavate gem probes `defined?(Excavate::Native)` to route
# through the Rust engine and falls back to its pure-Ruby extractors
# when this gem is absent or the extension was skipped.
# The cross-built gems stage one binary per Ruby ABI
# (lib/<gem>/<major>.<minor>/<ext>.so); source installs compile a
# single binary directly under lib/<gem>/.
begin
  abi = RUBY_VERSION.split(".")[0, 2].join(".")
  require "excavate_ruby/#{abi}/excavate_ruby"
rescue LoadError
  require "excavate_ruby/excavate_ruby"
end
