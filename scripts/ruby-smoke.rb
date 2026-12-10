#!/usr/bin/env ruby
# frozen_string_literal: true

# Smoke test for the excavate-ruby magnus extension. Run after
# building; the script locates the cdylib in target/debug and copies
# it next to itself as excavate_ruby.<DLEXT>:
#
#   ruby scripts/ruby-smoke.rb fixtures/hello.zip

require "fileutils"
require "rbconfig"

ext = RbConfig::CONFIG["DLEXT"]
dir = __dir__
unless File.exist?(File.join(dir, "excavate_ruby.#{ext}"))
  built = Dir.glob(File.join(dir, "..", "target", "debug", "libexcavate_ruby.{dylib,so}")).first
  raise "extension not built" unless built

  FileUtils.cp(built, File.join(dir, "excavate_ruby.#{ext}"))
end
$LOAD_PATH.unshift(dir)
require "excavate_ruby"

data = File.binread(ARGV.fetch(0))
raise "detect wrong" unless Excavate.detect(data) == "zip"

files = Excavate.extract(data, "hello.zip")
expected = [["hello.txt", "hello\n"], ["dir/nested.txt", "nested\n"]]
raise "extract mismatch: #{files}" unless files.map { |p, c| [p, c] } == expected

begin
  Excavate.extract("plainly not an archive", "plain.txt")
  raise "non-archive extraction did not raise"
rescue RuntimeError
  # Ruby parity: the root of a non-archive is an UnknownArchive error.
end

puts "ruby smoke: detect ok, #{files.length} files extracted, non-archive raises"
