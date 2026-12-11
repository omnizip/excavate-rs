#!/usr/bin/env ruby
# frozen_string_literal: true

# Runs AFTER `gem install` of a built excavate_ruby gem: the extension
# must load, detect must work, and a non-archive must raise.

require "excavate_ruby"

raise "Excavate::Native missing — extension did not load" unless defined?(Excavate::Native)

raise "detect wrong" unless Excavate::Native.detect("PK\x03\x04junk") == "zip"

rescued = false
begin
  Excavate::Native.extract("plainly not an archive", "plain.txt")
rescue ::RuntimeError
  rescued = true
end
raise "non-archive did not raise" unless rescued

puts "excavate_ruby installed-gem smoke: detect ok, non-archive raises"
